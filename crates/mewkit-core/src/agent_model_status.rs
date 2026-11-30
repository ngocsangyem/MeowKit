//! The status of one installed agent file against its configured model.
//!
//! No stored state: three byte strings decide it — what is on disk, what the
//! kit writes there with the current config, and the hash the ownership index
//! recorded when the file was last written.
use crate::fsx::sha256_hex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Disk equals what the kit writes with the current config.
    InSync,
    /// Disk is what was last written, but the config now resolves to another
    /// model: `apply` or the next `upgrade` writes it.
    Pending,
    /// Disk differs from the kit's output in the model field only.
    EditedModel,
    /// Disk differs beyond the model field: the file is the user's.
    Edited,
    /// The kit ships the agent; the file is not there.
    Absent,
    /// The runtime has no per-agent model field.
    NoField,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InSync => "in-sync",
            Self::Pending => "pending",
            Self::EditedModel => "edited-model",
            Self::Edited => "edited",
            Self::Absent => "absent",
            Self::NoField => "no-field",
        }
    }
}

/// Classify one agent file. `mask` returns a file's text without its model
/// line, so equal masks mean the two differ in the model field at most.
pub fn classify(
    no_field: bool,
    disk: Option<&[u8]>,
    expected: &[u8],
    recorded: Option<&str>,
    mask: impl Fn(&[u8]) -> String,
) -> Status {
    if no_field {
        return Status::NoField;
    }
    let Some(disk) = disk else {
        return Status::Absent;
    };
    if disk == expected {
        Status::InSync
    } else if recorded == Some(sha256_hex(disk).as_str()) {
        Status::Pending
    } else if mask(disk) == mask(expected) {
        Status::EditedModel
    } else {
        Status::Edited
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mask(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes)
            .lines()
            .filter(|l| !l.starts_with("model:"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    const KIT: &[u8] = b"name: t\nmodel: a\nbody\n";
    const CONFIGURED: &[u8] = b"name: t\nmodel: b\nbody\n";

    #[test]
    fn the_six_statuses() {
        let kit_hash = sha256_hex(KIT);
        let rec = Some(kit_hash.as_str());
        let c =
            |no_field, disk: Option<&[u8]>, expected| classify(no_field, disk, expected, rec, mask);
        assert_eq!(c(true, Some(KIT), KIT), Status::NoField);
        assert_eq!(c(false, None, KIT), Status::Absent);
        assert_eq!(c(false, Some(KIT), KIT), Status::InSync);
        assert_eq!(c(false, Some(KIT), CONFIGURED), Status::Pending);
        assert_eq!(
            c(false, Some(b"name: t\nmodel: z\nbody\n"), CONFIGURED),
            Status::EditedModel
        );
        assert_eq!(
            c(false, Some(b"name: t\nmodel: b\nmine\n"), CONFIGURED),
            Status::Edited
        );
    }

    #[test]
    fn a_file_with_no_record_is_never_pending() {
        assert_eq!(
            classify(false, Some(KIT), CONFIGURED, None, mask),
            Status::EditedModel
        );
    }
}
