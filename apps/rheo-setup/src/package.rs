//! The files that travel after the program, in the same file: each one as its
//! name and its contents with their lengths, and at the end the length of all
//! of it, a checksum and a mark.

/// Every file of Rheo, and no other can be in a package. The first one is the
/// engine.
pub const FILES: [&str; 5] = [
    "rheo.exe",
    "rheo-ui.exe",
    "rheo-watchdog.exe",
    "rheoctl.exe",
    "rheo.ico",
];

const MARK: &[u8; 8] = b"RHEOPKG1";
const END: usize = 24;

/// What an installer has inside.
#[derive(Debug, PartialEq, Eq)]
pub struct Package<'a> {
    /// The program itself, without the files.
    pub program: &'a [u8],
    /// Names and contents.
    pub files: Vec<(&'a str, &'a [u8])>,
}

/// Puts the files after a program.
pub fn pack(program: &[u8], files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, contents) in files {
        body.extend((name.len() as u64).to_le_bytes());
        body.extend(name.as_bytes());
        body.extend((contents.len() as u64).to_le_bytes());
        body.extend(contents);
    }
    let mut whole = program.to_vec();
    whole.extend(&body);
    whole.extend((body.len() as u64).to_le_bytes());
    whole.extend(checksum(&body).to_le_bytes());
    whole.extend(MARK);
    whole
}

/// Takes them apart. `None` if there is nothing after the program, or if it is
/// not complete.
pub fn unpack(whole: &[u8]) -> Option<Package<'_>> {
    let (rest, end) = whole.split_at_checked(whole.len().checked_sub(END)?)?;
    let (length, sum, mark) = (number(&end[..8])?, number(&end[8..16])?, &end[16..]);
    if mark != MARK {
        return None;
    }
    let start = rest.len().checked_sub(usize::try_from(length).ok()?)?;
    let (program, mut body) = rest.split_at(start);
    if checksum(body) != sum {
        return None;
    }
    let mut files = Vec::new();
    while !body.is_empty() {
        let name = std::str::from_utf8(take(&mut body)?).ok()?;
        // They become paths.
        if !FILES.contains(&name) {
            return None;
        }
        files.push((name, take(&mut body)?));
    }
    Some(Package { program, files })
}

fn take<'a>(body: &mut &'a [u8]) -> Option<&'a [u8]> {
    let (length, rest) = body.split_at_checked(8)?;
    let (taken, rest) = rest.split_at_checked(usize::try_from(number(length)?).ok()?)?;
    *body = rest;
    Some(taken)
}

fn number(bytes: &[u8]) -> Option<u64> {
    Some(u64::from_le_bytes(bytes.try_into().ok()?))
}

/// FNV-1a. It finds a damaged download, not somebody who wants to deceive.
fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_packed_is_unpacked() {
        let files = [("rheo.exe", vec![1, 2, 3]), ("rheo.ico", Vec::new())];
        let whole = pack(b"program", &files);
        let package = unpack(&whole).unwrap();
        assert_eq!(package.program, b"program");
        assert_eq!(
            package.files,
            [("rheo.exe", &[1, 2, 3][..]), ("rheo.ico", &[][..])]
        );
        assert!(unpack(&pack(b"", &[])).unwrap().files.is_empty());
    }

    #[test]
    fn anything_damaged_or_strange_is_refused() {
        let whole = pack(b"program", &[("rheo.exe", vec![7; 100])]);
        for length in 0..whole.len() {
            assert_eq!(unpack(&whole[..length]), None, "{length}");
        }
        // The program is not checked: Windows would not have started it.
        for place in 7..whole.len() {
            let mut damaged = whole.clone();
            damaged[place] ^= 1;
            assert_eq!(unpack(&damaged), None, "{place}");
        }
        for name in [r"..\rheo.exe", "other.exe", ""] {
            assert_eq!(unpack(&pack(b"", &[(name, Vec::new())])), None);
        }
    }
}
