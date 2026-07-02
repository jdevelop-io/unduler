/// A raw version-control commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub hash: String,
    pub message: String,
    pub author: String,
    /// Commit time as Unix epoch seconds, stored as a string to keep the
    /// domain free of any date library.
    pub date: String,
    pub changed_paths: Vec<String>,
}
