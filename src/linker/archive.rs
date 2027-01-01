//! Ordinary System V archives. Member offsets in the symbol index point
//! to the 60-byte headers, not to the start of the ELF data.

use super::dynamic::Imports;
use super::{Linker, ObjectName, input};
use crate::hash::HashMap;

struct Member<'a> {
    offset: usize,
    name: &'a str,
    bytes: &'a [u8],
}

fn decimal(field: &str) -> Option<usize> {
    if !field.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    field.parse().ok()
}

fn long_names(mut table: &[u8]) -> Result<HashMap<usize, &str>, String> {
    let len = table.len();
    let mut names = HashMap::default();
    while !table.is_empty() && table != b"\n" {
        let offset = len - table.len();
        let end = table
            .iter()
            .position(|&b| b == b'\n')
            .ok_or("unterminated archive name")?;
        let name = table[..end]
            .strip_suffix(b"/")
            .ok_or("invalid archive name")?;
        names.insert(
            offset,
            std::str::from_utf8(name).map_err(|_| "invalid archive name")?,
        );
        table = &table[end + 1..];
    }
    Ok(names)
}

fn members(bytes: &[u8]) -> Result<(Vec<Member<'_>>, Option<&[u8]>), String> {
    if bytes.starts_with(b"!<thin>\n") {
        return Err("thin archives are unsupported".into());
    }
    let mut rest = bytes
        .strip_prefix(b"!<arch>\n")
        .ok_or("invalid archive magic")?;
    let mut members = Vec::new();
    let mut names = None;
    let mut index = None;
    while !rest.is_empty() {
        let offset = bytes.len() - rest.len();
        let (header, data) = rest
            .split_at_checked(60)
            .ok_or("truncated archive header")?;
        if &header[58..] != b"`\n" {
            return Err(format!("invalid archive header at offset {offset}"));
        }
        let size = std::str::from_utf8(&header[48..58])
            .ok()
            .and_then(|s| decimal(s.trim_end_matches(' ')))
            .ok_or("invalid archive member size")?;
        let (data, tail) = data
            .split_at_checked(size)
            .ok_or("truncated archive member")?;
        rest = if size % 2 == 0 {
            tail
        } else {
            tail.strip_prefix(b"\n")
                .ok_or("invalid archive member padding")?
        };
        let field = std::str::from_utf8(&header[..16])
            .map_err(|_| "invalid archive name")?
            .trim_end_matches(' ');
        let name = match field {
            "/" => {
                if index.replace(data).is_some() {
                    return Err("multiple archive symbol indexes".into());
                }
                continue;
            }
            "//" => {
                if names.replace(long_names(data)?).is_some() {
                    return Err("multiple archive name tables".into());
                }
                continue;
            }
            _ if field.starts_with('/') => {
                let at = decimal(&field[1..]).ok_or("invalid archive name offset")?;
                *names
                    .as_ref()
                    .and_then(|table| table.get(&at))
                    .ok_or("invalid archive name offset")?
            }
            _ => field
                .strip_suffix('/')
                .ok_or("invalid archive member name")?,
        };
        if name.is_empty() || name.contains('\0') {
            return Err("invalid archive member name".into());
        }
        members.push(Member {
            offset,
            name,
            bytes: data,
        });
    }
    Ok((members, index))
}

// GNU ar writes a big-endian count, one offset per symbol, then the
// NUL-terminated names in the same order. Check the count before allocating.
fn symbols<'a>(index: &'a [u8], members: &[Member<'_>]) -> Result<Vec<(&'a str, usize)>, String> {
    const BAD: &str = "invalid archive symbol index";
    let (count, rest) = index.split_at_checked(4).ok_or(BAD)?;
    let count = u32::from_be_bytes(count.try_into().unwrap()) as usize;
    let (offsets, mut names) = rest.split_at_checked(count * 4).ok_or(BAD)?;
    let mut symbols = Vec::new();
    for offset in offsets.chunks_exact(4) {
        let offset = u32::from_be_bytes(offset.try_into().unwrap()) as usize;
        let member = members
            .binary_search_by_key(&offset, |m| m.offset)
            .map_err(|_| "invalid archive member offset")?;
        let end = names.iter().position(|&b| b == 0).ok_or(BAD)?;
        let name = std::str::from_utf8(&names[..end]).map_err(|_| BAD)?;
        if name.is_empty() {
            return Err(BAD.into());
        }
        symbols.push((name, member));
        names = &names[end + 1..];
    }
    if !names.is_empty() && names != [0] {
        return Err(BAD.into());
    }
    Ok(symbols)
}

impl<'a> Linker<'a> {
    fn wants(&self, name: &str, imports: &Imports<'_>) -> Result<bool, String> {
        let needed = self.undefined.contains(name)
            || imports.needs(name) && !self.definitions.contains_key(name);
        Ok(needed && !imports.provides(name)?)
    }

    pub(super) fn archive(
        &mut self,
        path: &'a str,
        bytes: &'a [u8],
        whole: bool,
        imports: &Imports<'_>,
    ) -> Result<(), String> {
        let error = |e: String| format!("{path}: {e}");
        let (members, index) = members(bytes).map_err(error)?;
        let file = |m: &Member<'a>| ObjectName {
            path,
            member: Some(m.name),
        };
        if whole {
            return members.iter().try_for_each(|member| {
                let file = file(member);
                self.add(file, member.bytes)
                    .map_err(|e| format!("{file}: {e}"))
            });
        }
        let symbols = if let Some(index) = index {
            symbols(index, &members).map_err(error)?
        } else {
            let mut symbols = Vec::new();
            for (i, m) in members.iter().enumerate() {
                let names = input::definitions(m.bytes).map_err(|e| format!("{}: {e}", file(m)))?;
                symbols.extend(names.into_iter().map(|name| (name, i)));
            }
            symbols
        };

        // Every reference to a name goes to its first provider, so a shared
        // library earlier on the command line makes a member unnecessary.
        // A selected member can introduce references to earlier members.
        // Repeat only this archive, and keep the first provider of each name.
        loop {
            let mut changed = false;
            for &(name, i) in &symbols {
                if self.wants(name, imports)? {
                    let member = &members[i];
                    let file = file(member);
                    self.add(file, member.bytes)
                        .map_err(|e| format!("{file}: {e}"))?;
                    if !self.definitions.contains_key(name) {
                        return Err(format!(
                            "{file}: archive index lists missing symbol '{name}'"
                        ));
                    }
                    changed = true;
                }
            }
            if !changed {
                return Ok(());
            }
        }
    }
}
