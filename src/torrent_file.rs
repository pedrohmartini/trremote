//! Leitura mínima de arquivos .torrent (bencode): nome e lista de arquivos,
//! no mesmo formato de caminhos que o Transmission usa ("Nome/sub/arquivo").

#[derive(Debug, Clone, PartialEq)]
pub struct TorrentMeta {
    pub name: String,
    pub files: Vec<(String, i64)>,
}

impl TorrentMeta {
    pub fn total_size(&self) -> i64 {
        self.files.iter().map(|(_, l)| l).sum()
    }
}

#[derive(Debug, Clone, PartialEq)]
enum B<'a> {
    Int(i64),
    Bytes(&'a [u8]),
    List(Vec<B<'a>>),
    Dict(Vec<(&'a [u8], B<'a>)>),
}

impl<'a> B<'a> {
    fn get(&self, key: &str) -> Option<&B<'a>> {
        match self {
            B::Dict(d) => d.iter().find(|(k, _)| *k == key.as_bytes()).map(|(_, v)| v),
            _ => None,
        }
    }
    fn str(&self) -> Option<String> {
        match self {
            B::Bytes(b) => Some(String::from_utf8_lossy(b).into_owned()),
            _ => None,
        }
    }
    fn int(&self) -> Option<i64> {
        match self {
            B::Int(i) => Some(*i),
            _ => None,
        }
    }
}

fn parse<'a>(data: &'a [u8], pos: &mut usize, depth: usize) -> Option<B<'a>> {
    if depth > 64 {
        return None;
    }
    match *data.get(*pos)? {
        b'i' => {
            let end = *pos + data[*pos..].iter().position(|&c| c == b'e')?;
            let n = std::str::from_utf8(&data[*pos + 1..end]).ok()?.parse().ok()?;
            *pos = end + 1;
            Some(B::Int(n))
        }
        b'l' => {
            *pos += 1;
            let mut v = Vec::new();
            while *data.get(*pos)? != b'e' {
                v.push(parse(data, pos, depth + 1)?);
            }
            *pos += 1;
            Some(B::List(v))
        }
        b'd' => {
            *pos += 1;
            let mut v = Vec::new();
            while *data.get(*pos)? != b'e' {
                let B::Bytes(k) = parse(data, pos, depth + 1)? else { return None };
                let val = parse(data, pos, depth + 1)?;
                v.push((k, val));
            }
            *pos += 1;
            Some(B::Dict(v))
        }
        b'0'..=b'9' => {
            let colon = *pos + data[*pos..].iter().position(|&c| c == b':')?;
            let len: usize = std::str::from_utf8(&data[*pos..colon]).ok()?.parse().ok()?;
            let start = colon + 1;
            let end = start.checked_add(len)?;
            let bytes = data.get(start..end)?;
            *pos = end;
            Some(B::Bytes(bytes))
        }
        _ => None,
    }
}

pub fn parse_torrent(data: &[u8]) -> Option<TorrentMeta> {
    let root = parse(data, &mut 0, 0)?;
    let info = root.get("info")?;
    let name = info.get("name.utf-8").or_else(|| info.get("name"))?.str()?;
    let files = match info.get("files") {
        Some(B::List(list)) => list
            .iter()
            .filter_map(|f| {
                let length = f.get("length")?.int()?;
                let B::List(parts) = f.get("path.utf-8").or_else(|| f.get("path"))? else { return None };
                let mut path = name.clone();
                for p in parts {
                    path.push('/');
                    path.push_str(&p.str()?);
                }
                Some((path, length))
            })
            .collect(),
        _ => vec![(name.clone(), info.get("length")?.int()?)],
    };
    Some(TorrentMeta { name, files })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_file() {
        let t = b"d4:infod6:lengthi42e4:name5:a.isoee";
        let m = parse_torrent(t).unwrap();
        assert_eq!(m.name, "a.iso");
        assert_eq!(m.files, vec![("a.iso".into(), 42)]);
    }

    #[test]
    fn multi_file() {
        let t = b"d4:infod5:filesld6:lengthi1e4:pathl3:sub5:x.txteed6:lengthi2e4:pathl5:y.txteee4:name3:diree";
        let m = parse_torrent(t).unwrap();
        assert_eq!(m.files, vec![("dir/sub/x.txt".into(), 1), ("dir/y.txt".into(), 2)]);
        assert_eq!(m.total_size(), 3);
    }

    #[test]
    fn garbage_is_rejected() {
        assert!(parse_torrent(b"not a torrent").is_none());
        assert!(parse_torrent(b"d4:infod4:name99999999999:xee").is_none());
    }
}
