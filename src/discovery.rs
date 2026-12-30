use crate::Result;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use std::collections::{HashMap, HashSet};
use std::{net::Ipv4Addr, time::Duration};
use tokio::{process::Command, time::timeout};

#[derive(Deserialize, Serialize, Clone)]
pub struct Interface {
    pub id: u32,
    name: String,
    pub ip: Ipv4Addr,
    prefix: u8,
    gateway: Option<Ipv4Addr>,
    #[serde(default)]
    mask: String,
    #[serde(default)]
    pub subnet: String,
}
impl Interface {
    fn network(&mut self) -> Result<()> {
        if self.prefix > 32 {
            return Err("prefixo inválido".into());
        }
        let mask = Ipv4Addr::from(u32::MAX.checked_shl(32 - self.prefix as u32).unwrap_or(0));
        self.mask = mask.to_string();
        self.subnet = format!("{}/{}", self.ip & mask, self.prefix);
        Ok(())
    }
    pub fn accepts(&self, ip: Ipv4Addr) -> bool {
        let mask = Ipv4Addr::from(u32::MAX.checked_shl(32 - self.prefix as u32).unwrap_or(0));
        let base = self.ip & mask;
        ip != self.ip
            && !ip.is_multicast()
            && !ip.is_loopback()
            && !ip.is_unspecified()
            && !ip.is_broadcast()
            && ip & mask == base
            && (self.prefix >= 31 || (ip != base && ip != (base | !mask)))
    }
}
#[derive(Deserialize, Clone)]
pub struct Neighbor {
    pub ip: Ipv4Addr,
    pub mac: Option<String>,
    pub hostname: Option<String>,
    state: String,
}
impl Neighbor {
    pub fn status(&self) -> &'static str {
        match self.state.as_str() {
            "Reachable" => "reachable",
            "Unreachable" => "unreachable",
            _ => "unknown",
        }
    }
}
#[derive(Deserialize)]
pub struct Snapshot {
    interfaces: Vec<Interface>,
    neighbors: HashMap<u32, Box<RawValue>>,
}

enum Source {
    Windows,
    Synthetic(Option<Box<RawValue>>),
}

pub struct Job {
    pub id: u32,
    nets: Vec<Interface>,
    source: Source,
}

async fn read<T: serde::de::DeserializeOwned>(id: Option<u32>, limit: Duration) -> Result<T> {
    if !cfg!(windows) {
        return Err("adaptador disponível apenas no Windows".into());
    }
    let mut cmd = Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        include_str!("windows.ps1"),
    ])
    .kill_on_drop(true)
    .env_remove("SENTINEL_INDEX");
    if let Some(i) = id {
        cmd.env("SENTINEL_INDEX", i.to_string());
    }
    let out = timeout(limit, cmd.output()).await??;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned().into());
    }
    Ok(serde_json::from_slice(&out.stdout)?)
}
pub async fn interfaces(limit: Duration) -> Result<Vec<Interface>> {
    prepare(read(None, limit).await?)
}
fn prepare(mut rows: Vec<Interface>) -> Result<Vec<Interface>> {
    for row in &mut rows {
        row.network()?
    }
    Ok(rows)
}
pub async fn jobs(ids: &[u32], limit: Duration, snapshot: Option<Snapshot>) -> Result<Vec<Job>> {
    let (nets, mut neighbors) = match snapshot {
        Some(s) => (s.interfaces, Some(s.neighbors)),
        None => (read::<Vec<Interface>>(None, limit).await?, None),
    };
    let mut unique = HashSet::new();
    Ok(ids
        .iter()
        .copied()
        .filter(|id| unique.insert(*id))
        .map(|id| Job {
            id,
            nets: nets.iter().filter(|n| n.id == id).cloned().collect(),
            source: match &mut neighbors {
                None => Source::Windows,
                Some(map) => Source::Synthetic(map.remove(&id)),
            },
        })
        .collect())
}

pub struct Batch {
    pub scopes: Vec<Interface>,
    pub rows: Vec<Neighbor>,
    pub errors: Vec<String>,
}

pub async fn collect(job: Job, limit: Duration) -> Result<Batch> {
    let Job { id, nets, source } = job;
    if nets.is_empty() {
        return Err("interface indisponível".into());
    }
    let mut rows: Vec<Neighbor> = match source {
        Source::Windows => read(Some(id), limit).await?,
        Source::Synthetic(data) => serde_json::from_str(data.ok_or("vizinhos ausentes")?.get())?,
    };
    let local: HashSet<_> = nets.iter().map(|n| n.ip).collect();
    rows.retain(|r| !local.contains(&r.ip) && r.state != "Incomplete");
    for r in &mut rows {
        r.mac = r
            .mac
            .take()
            .map(|mut m| {
                m.make_ascii_uppercase();
                if m.contains('-') {
                    m.replace('-', ":")
                } else {
                    m
                }
            })
            .filter(|m| {
                m != "00:00:00:00:00:00"
                    && m != "FF:FF:FF:FF:FF:FF"
                    && m.split(':').count() == 6
                    && m.split(':')
                        .all(|part| part.len() == 2 && part.bytes().all(|b| b.is_ascii_hexdigit()))
            });
    }
    let mut batch = Batch {
        scopes: Vec::new(),
        rows,
        errors: Vec::new(),
    };
    let mut seen = HashSet::new();
    for mut net in nets {
        if let Err(e) = net.network() {
            batch.errors.push(format!("{}/{}: {e}", net.ip, net.prefix));
            continue;
        }
        if seen.insert(net.subnet.clone()) {
            batch.scopes.push(net);
        }
    }
    Ok(batch)
}
#[test]
fn scope() {
    let mut n: Interface =
        serde_json::from_str(r#"{"id":1,"name":"test","ip":"192.0.2.130","prefix":25}"#).unwrap();
    n.network().unwrap();
    assert_eq!(n.subnet, "192.0.2.128/25");
    assert_eq!(n.mask, "255.255.255.128");
    for last in [0, 127, 128, 130, 255] {
        assert!(!n.accepts(Ipv4Addr::new(192, 0, 2, last)))
    }
    assert!(n.accepts(Ipv4Addr::new(192, 0, 2, 129)));
}

#[tokio::test]
async fn overlapping_subnets_share_one_inventory() -> Result<()> {
    let snapshot: Snapshot = serde_json::from_str(
        r#"{
      "interfaces":[{"id":7,"ip":"192.0.2.1","name":"lab","prefix":24},
                    {"id":7,"ip":"192.0.2.2","name":"lab","prefix":25}],
      "neighbors":{"7":[{"ip":"192.0.2.9","state":"Reachable","mac":"02-00-00-00-00-ab"},
                        {"ip":"192.0.2.180","state":"Stale"}]}
    }"#,
    )?;
    let limit = Duration::from_secs(1);
    let job = jobs(&[7], limit, Some(snapshot)).await?.pop().unwrap();
    let batch = collect(job, limit).await?;
    assert_eq!(batch.rows.len(), 2);
    assert_eq!(batch.rows[0].mac.as_deref(), Some("02:00:00:00:00:AB"));
    let counts: Vec<_> = batch
        .scopes
        .iter()
        .map(|n| batch.rows.iter().filter(|r| n.accepts(r.ip)).count())
        .collect();
    assert_eq!(counts, [2, 1]);
    Ok(())
}
