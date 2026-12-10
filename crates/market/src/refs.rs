use std::collections::BTreeMap;

use crate::registry::hex_id;

#[derive(Debug, Default)]
pub struct References {
    pub default_branch: Option<String>,
    pub heads: BTreeMap<String, String>,
    pub tags: BTreeMap<String, String>,
}

pub fn advertised_refs(mut packets: &[u8]) -> Option<References> {
    let mut refs = References::default();
    let mut peeled = BTreeMap::new();
    let mut head = None;
    let mut advertised = false;
    while !packets.is_empty() {
        let length =
            usize::from_str_radix(std::str::from_utf8(packets.get(..4)?).ok()?, 16).ok()?;
        if length == 0 {
            packets = &packets[4..];
            continue;
        }
        let payload = std::str::from_utf8(packets.get(4..length)?)
            .ok()?
            .trim_end_matches('\n');
        packets = &packets[length..];
        if payload == "# service=git-upload-pack" {
            advertised = true;
            continue;
        }
        let (line, capabilities) = payload.split_once('\0').unwrap_or((payload, ""));
        let (pin, name) = line.split_once(' ')?;
        if !hex_id(pin, 40) {
            return None;
        }
        let map = if let Some(branch) = name.strip_prefix("refs/heads/") {
            (&mut refs.heads, branch)
        } else if let Some(tag) = name.strip_prefix("refs/tags/") {
            tag.strip_suffix("^{}")
                .map_or((&mut refs.tags, tag), |tag| (&mut peeled, tag))
        } else {
            if name == "HEAD" {
                head = Some(pin);
                refs.default_branch = capabilities
                    .split_whitespace()
                    .find_map(|item| item.strip_prefix("symref=HEAD:refs/heads/"))
                    .map(str::to_owned);
            }
            continue;
        };
        if map.1.is_empty() || map.0.insert(map.1.to_owned(), pin.to_owned()).is_some() {
            return None;
        }
    }
    if !advertised || refs.heads.is_empty() {
        return None;
    }
    if let (Some(branch), Some(head)) = (&refs.default_branch, head)
        && refs.heads.get(branch).is_none_or(|pin| pin != head)
    {
        return None;
    }
    for (tag, commit) in peeled {
        *refs.tags.get_mut(&tag)? = commit;
    }
    Some(refs)
}

pub fn main_commit(bytes: &[u8], branch: &str) -> Option<String> {
    advertised_refs(bytes)?.heads.remove(branch)
}
