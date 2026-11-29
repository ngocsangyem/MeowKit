//! The three data files, read into rows.

pub struct Row {
    pub kind: String,
    pub key: String,
    pub tag: String,
    pub hashes: Vec<String>,
    pub reason: String,
}

pub struct Protected {
    pub identifier: String,
    /// `surface` or `surface@runtime,runtime`; empty when the identifier only
    /// covers name occurrences and has no fixed home.
    pub homes: Vec<String>,
}

pub struct NameReason {
    pub surface: String,
    pub snippet: String,
    pub reason: String,
}

fn data_lines(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| l.split('\t').collect())
}

pub fn parse_manifest(text: &str) -> Vec<Row> {
    data_lines(text)
        .map(|f| Row {
            kind: f[0].to_owned(),
            key: f[1].to_owned(),
            tag: f[2].to_owned(),
            hashes: f
                .get(3)
                .filter(|h| **h != "-")
                .map(|h| h.split(',').map(str::to_owned).collect())
                .unwrap_or_default(),
            reason: f.get(4).map_or("", |r| r.trim()).to_owned(),
        })
        .collect()
}

pub fn parse_protected(text: &str) -> Vec<Protected> {
    data_lines(text)
        .map(|f| Protected {
            identifier: f[0].to_owned(),
            homes: f
                .get(1)
                .filter(|h| **h != "-")
                .map(|h| h.split(' ').map(str::to_owned).collect())
                .unwrap_or_default(),
        })
        .collect()
}

pub fn parse_reasons(text: &str) -> Vec<NameReason> {
    data_lines(text)
        .map(|f| NameReason {
            surface: f[0].to_owned(),
            snippet: f[1].to_owned(),
            reason: f.get(2).map_or("", |r| r.trim()).to_owned(),
        })
        .collect()
}
