//! Protected save planning and atomic file writing (M01 / RC1).
//!
//! Decoupled from `SkissaApp` so planning rules, conflict detection, and
//! race-safe atomic writes can be exhaustively unit-tested in isolation.

use std::collections::HashSet;
use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Lightweight disk fingerprint captured when a file is queued.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceStamp {
    pub len: u64,
    pub modified: Option<SystemTime>,
}

/// Captures the current size and modification time of `path`, if readable.
pub fn capture_source_stamp(path: &Path) -> Option<SourceStamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some(SourceStamp {
        len: meta.len(),
        modified: meta.modified().ok(),
    })
}

/// Returns `true` if `path` still exists and matches `expected`.
pub fn stamp_matches(path: &Path, expected: &SourceStamp) -> bool {
    capture_source_stamp(path).as_ref() == Some(expected)
}

/// Borrowed view of a queue item for save planning.
#[derive(Clone, Debug)]
pub struct SaveCandidate<'a> {
    pub id: u64,
    pub orig_name: &'a str,
    pub source_path: Option<&'a Path>,
    pub source_stamp: Option<&'a SourceStamp>,
    pub orig_bytes: &'a [u8],
    pub out_bytes: Option<Arc<[u8]>>,
    pub out_name: Option<&'a str>,
    pub same_format: bool,
    pub is_done: bool,
    pub is_error: bool,
}

/// One validated decision produced by [`plan_folder_export`].
#[derive(Clone, Debug)]
#[allow(dead_code)]
pub enum PlanAction {
    Write {
        id: u64,
        dest: PathBuf,
        bytes: Arc<[u8]>,
    },
    SkipUnchanged {
        id: u64,
        name: String,
    },
    SkipNotDone {
        id: u64,
        name: String,
    },
    ConflictOccupied {
        id: u64,
        dest: PathBuf,
    },
    ConflictDuplicateTarget {
        id: u64,
        dest: PathBuf,
    },
    ConflictStaleSource {
        id: u64,
        name: String,
    },
}

/// Preflighted batch save plan.
#[derive(Clone, Debug, Default)]
pub struct SavePlan {
    pub actions: Vec<PlanAction>,
}

#[allow(dead_code)]
impl SavePlan {
    pub fn write_count(&self) -> usize {
        self.actions
            .iter()
            .filter(|a| matches!(a, PlanAction::Write { .. }))
            .count()
    }

    pub fn skip_count(&self) -> usize {
        self.actions
            .iter()
            .filter(|a| {
                matches!(
                    a,
                    PlanAction::SkipUnchanged { .. } | PlanAction::SkipNotDone { .. }
                )
            })
            .count()
    }

    pub fn conflict_count(&self) -> usize {
        self.actions
            .iter()
            .filter(|a| {
                matches!(
                    a,
                    PlanAction::ConflictOccupied { .. }
                        | PlanAction::ConflictDuplicateTarget { .. }
                        | PlanAction::ConflictStaleSource { .. }
                )
            })
            .count()
    }

    pub fn summary_line(&self) -> String {
        let w = self.write_count();
        let s = self.skip_count();
        let c = self.conflict_count();
        format!("Plan: {w} to write · {s} skipped · {c} conflict(s)")
    }
}

/// Outcome of executing a [`SavePlan`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaveReport {
    pub written: Vec<(u64, PathBuf)>,
    pub skipped: usize,
    pub conflicts: Vec<String>,
    pub failed: Vec<(String, String)>,
}

impl SaveReport {
    /// Always reports written, skipped, conflict, and failure counts plus details.
    pub fn summary_line(&self) -> String {
        let mut line = format!(
            "Saved {} · {} skipped · {} conflict(s) · {} failed",
            self.written.len(),
            self.skipped,
            self.conflicts.len(),
            self.failed.len()
        );
        if !self.conflicts.is_empty() {
            line.push_str(&format!(" — Conflicts: {}", self.conflicts.join("; ")));
        }
        if !self.failed.is_empty() {
            let errs: Vec<String> = self
                .failed
                .iter()
                .map(|(target, err)| format!("{target}: {err}"))
                .collect();
            line.push_str(&format!(" — Failed: {}", errs.join("; ")));
        }
        line
    }
}

/// Sanitizes a filename to a safe basename without path separators, control characters,
/// or leading dots.
pub(crate) fn sanitize_filename(raw: &str) -> String {
    let base = raw
        .rsplit(['/', '\\'])
        .find(|seg| !seg.is_empty())
        .unwrap_or("");
    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control() && *c != '/' && *c != '\\')
        .collect();
    let trimmed = cleaned.trim().trim_start_matches('.');
    if trimmed.is_empty() {
        "image".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn target_parent(dest: &Path) -> &Path {
    match dest.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    }
}

/// Plans a copy-only protected batch export into `dest_dir`.
///
/// Works for both disk-backed files and bundled in-memory samples. Never overwrites
/// occupied destinations and rejects stale sources and case-insensitive collisions.
pub fn plan_folder_export(candidates: &[SaveCandidate<'_>], dest_dir: &Path) -> SavePlan {
    let mut actions = Vec::with_capacity(candidates.len());
    let mut seen_targets: HashSet<String> = HashSet::new();

    for c in candidates {
        if !c.is_done || c.is_error {
            actions.push(PlanAction::SkipNotDone {
                id: c.id,
                name: c.orig_name.to_owned(),
            });
            continue;
        }
        let Some(bytes) = c.out_bytes.clone() else {
            actions.push(PlanAction::SkipNotDone {
                id: c.id,
                name: c.orig_name.to_owned(),
            });
            continue;
        };

        if let (Some(src), Some(expected)) = (c.source_path, c.source_stamp)
            && !stamp_matches(src, expected)
        {
            actions.push(PlanAction::ConflictStaleSource {
                id: c.id,
                name: c.orig_name.to_owned(),
            });
            continue;
        }

        if c.same_format && bytes.as_ref() == c.orig_bytes {
            actions.push(PlanAction::SkipUnchanged {
                id: c.id,
                name: c.orig_name.to_owned(),
            });
            continue;
        }

        let safe_name = sanitize_filename(c.out_name.unwrap_or(c.orig_name));
        let dest = dest_dir.join(&safe_name);
        let target_key = safe_name.to_lowercase();

        if !seen_targets.insert(target_key) {
            actions.push(PlanAction::ConflictDuplicateTarget { id: c.id, dest });
            continue;
        }

        // `symlink_metadata` catches broken symlinks as well as regular files/dirs.
        if std::fs::symlink_metadata(&dest).is_ok() {
            actions.push(PlanAction::ConflictOccupied { id: c.id, dest });
            continue;
        }

        actions.push(PlanAction::Write {
            id: c.id,
            dest,
            bytes,
        });
    }

    SavePlan { actions }
}

fn write_temp_synced(dest: &Path, data: &[u8]) -> Result<PathBuf, String> {
    let parent = target_parent(dest);
    let hint = dest
        .file_name()
        .and_then(|n| n.to_str())
        .map(sanitize_filename)
        .unwrap_or_else(|| "export".to_owned());
    let pid = std::process::id();

    let (tmp_path, mut file) = {
        let mut opened = None;
        for _ in 0..32 {
            let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let candidate = parent.join(format!(".skissa.{hint}.{pid}.{seq}.tmp"));
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&candidate)
            {
                Ok(f) => {
                    opened = Some((candidate, f));
                    break;
                }
                Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
                Err(err) => {
                    return Err(format!(
                        "Could not create temp file in {}: {err}",
                        parent.display()
                    ));
                }
            }
        }
        opened.ok_or_else(|| {
            format!(
                "Could not allocate unique temp file in {}",
                parent.display()
            )
        })?
    };

    let io_res = (|| -> std::io::Result<()> {
        file.write_all(data)?;
        file.sync_all()?;
        Ok(())
    })();
    drop(file);

    if let Err(err) = io_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("Write failed for {}: {err}", dest.display()));
    }

    Ok(tmp_path)
}

/// Atomically writes a brand-new file at `dest` without ever clobbering an existing entry,
/// even under concurrent races (`hard_link` + `remove_file`). Cleans up the temp file on error.
pub fn write_new_file_atomic(dest: &Path, data: &[u8]) -> Result<(), String> {
    let tmp_path = write_temp_synced(dest, data)?;
    if let Err(err) = std::fs::hard_link(&tmp_path, dest) {
        let _ = std::fs::remove_file(&tmp_path);
        if err.kind() == ErrorKind::AlreadyExists {
            return Err(format!("Destination already exists: {}", dest.display()));
        }
        return Err(format!(
            "Could not commit new file {}: {err}",
            dest.display()
        ));
    }
    let _ = std::fs::remove_file(&tmp_path);
    Ok(())
}

/// Atomically replaces `dest` using a synced unique temp file and rename.
/// Intended only for explicit single-file Save As after an OS overwrite dialog.
pub fn write_replace_atomic(dest: &Path, data: &[u8]) -> Result<(), String> {
    let tmp_path = write_temp_synced(dest, data)?;
    if let Err(err) = std::fs::rename(&tmp_path, dest) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("Could not replace {}: {err}", dest.display()));
    }
    Ok(())
}

/// Executes a preflighted [`SavePlan`], collecting every written file, skip, conflict, and error.
pub fn execute_folder_export(plan: &SavePlan) -> SaveReport {
    let mut report = SaveReport::default();

    for action in &plan.actions {
        match action {
            PlanAction::Write { id, dest, bytes } => match write_new_file_atomic(dest, bytes) {
                Ok(()) => report.written.push((*id, dest.clone())),
                Err(err) => report.failed.push((dest.display().to_string(), err)),
            },
            PlanAction::SkipUnchanged { .. } | PlanAction::SkipNotDone { .. } => {
                report.skipped += 1;
            }
            PlanAction::ConflictOccupied { dest, .. } => {
                report
                    .conflicts
                    .push(format!("{} (already exists)", dest.display()));
            }
            PlanAction::ConflictDuplicateTarget { dest, .. } => {
                report
                    .conflicts
                    .push(format!("{} (duplicate target)", dest.display()));
            }
            PlanAction::ConflictStaleSource { name, .. } => {
                report
                    .conflicts
                    .push(format!("{name} (source changed since queueing)"));
            }
        }
    }

    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    struct TestDir(PathBuf);

    impl TestDir {
        fn new(label: &str) -> Self {
            static DIR_COUNTER: AtomicU64 = AtomicU64::new(0);
            let seq = DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
            let pid = std::process::id();
            let dir = std::env::temp_dir().join(format!("skissa-save-plan-{label}-{pid}-{seq}"));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("create temp test dir");
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }

        fn temp_leftovers(&self) -> Vec<PathBuf> {
            let mut found = Vec::new();
            if let Ok(rd) = std::fs::read_dir(&self.0) {
                for entry in rd.flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if name.starts_with(".skissa.") && name.ends_with(".tmp") {
                        found.push(entry.path());
                    }
                }
            }
            found
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn done_candidate<'a>(
        id: u64,
        orig_name: &'a str,
        orig_bytes: &'a [u8],
        out_bytes: &[u8],
        out_name: Option<&'a str>,
        same_format: bool,
    ) -> SaveCandidate<'a> {
        SaveCandidate {
            id,
            orig_name,
            source_path: None,
            source_stamp: None,
            orig_bytes,
            out_bytes: Some(Arc::from(out_bytes)),
            out_name,
            same_format,
            is_done: true,
            is_error: false,
        }
    }

    #[test]
    fn normal_export_writes_samples_and_disk_files_cleanly() {
        let src_dir = TestDir::new("normal-src");
        let dest_dir = TestDir::new("normal-dest");

        let disk_src = src_dir.path().join("photo.png");
        std::fs::write(&disk_src, b"original-photo-bytes").expect("write source");
        let stamp = capture_source_stamp(&disk_src).expect("capture stamp");

        let c_disk = SaveCandidate {
            id: 1,
            orig_name: "photo.png",
            source_path: Some(&disk_src),
            source_stamp: Some(&stamp),
            orig_bytes: b"original-photo-bytes",
            out_bytes: Some(Arc::from(&b"opt-photo"[..])),
            out_name: Some("photo.png"),
            same_format: true,
            is_done: true,
            is_error: false,
        };
        let c_sample = done_candidate(2, "sample.gif", b"orig-gif", b"opt-apng", Some("sample.png"), false);

        let plan = plan_folder_export(&[c_disk, c_sample], dest_dir.path());
        assert_eq!(plan.write_count(), 2);
        assert_eq!(plan.skip_count(), 0);
        assert_eq!(plan.conflict_count(), 0);
        assert_eq!(plan.summary_line(), "Plan: 2 to write · 0 skipped · 0 conflict(s)");

        let report = execute_folder_export(&plan);
        assert_eq!(report.written.len(), 2);
        assert_eq!(report.skipped, 0);
        assert!(report.conflicts.is_empty());
        assert!(report.failed.is_empty());
        assert_eq!(
            std::fs::read(dest_dir.path().join("photo.png")).unwrap(),
            b"opt-photo"
        );
        assert_eq!(
            std::fs::read(dest_dir.path().join("sample.png")).unwrap(),
            b"opt-apng"
        );
        assert_eq!(
            std::fs::read(&disk_src).unwrap(),
            b"original-photo-bytes",
            "copy-only export must never alter originals"
        );
        assert!(dest_dir.temp_leftovers().is_empty());
    }

    #[test]
    fn rejects_occupied_destination_and_never_clobbers() {
        let dest_dir = TestDir::new("occupied");
        let existing = dest_dir.path().join("icon.png");
        std::fs::write(&existing, b"keep-me").expect("seed occupied file");

        let c = done_candidate(1, "icon.png", b"orig-icon", b"new-icon", Some("icon.png"), true);
        let plan = plan_folder_export(&[c], dest_dir.path());

        assert_eq!(plan.write_count(), 0);
        assert_eq!(plan.conflict_count(), 1);
        assert!(matches!(plan.actions[0], PlanAction::ConflictOccupied { .. }));

        let report = execute_folder_export(&plan);
        assert!(report.written.is_empty());
        assert_eq!(report.conflicts.len(), 1);
        assert!(report.summary_line().contains("already exists"));
        assert_eq!(std::fs::read(&existing).unwrap(), b"keep-me");
    }

    #[test]
    fn rejects_case_insensitive_and_alias_duplicate_targets() {
        let dest_dir = TestDir::new("dup-target");
        let c1 = done_candidate(1, "Hero.PNG", b"orig-1", b"opt-1", Some("Hero.PNG"), true);
        let c2 = done_candidate(2, "hero.png", b"orig-2", b"opt-2", Some("hero.png"), true);
        let c3 = done_candidate(3, "hero.gif", b"orig-3", b"opt-3", Some("hero.png"), false);

        let plan = plan_folder_export(&[c1, c2, c3], dest_dir.path());
        assert_eq!(plan.write_count(), 1);
        assert_eq!(plan.conflict_count(), 2);
        assert!(matches!(plan.actions[0], PlanAction::Write { id: 1, .. }));
        assert!(matches!(
            plan.actions[1],
            PlanAction::ConflictDuplicateTarget { id: 2, .. }
        ));
        assert!(matches!(
            plan.actions[2],
            PlanAction::ConflictDuplicateTarget { id: 3, .. }
        ));
    }

    #[test]
    fn rejects_stale_source_stamp() {
        let src_dir = TestDir::new("stale-src");
        let dest_dir = TestDir::new("stale-dest");
        let disk_src = src_dir.path().join("edited.png");
        std::fs::write(&disk_src, b"v1-bytes").expect("write v1");
        let old_stamp = SourceStamp {
            len: 8,
            modified: Some(UNIX_EPOCH + Duration::from_secs(1)),
        };

        assert!(!stamp_matches(&disk_src, &old_stamp));

        let c = SaveCandidate {
            id: 7,
            orig_name: "edited.png",
            source_path: Some(&disk_src),
            source_stamp: Some(&old_stamp),
            orig_bytes: b"v1-bytes",
            out_bytes: Some(Arc::from(&b"v1-opt"[..])),
            out_name: Some("edited.png"),
            same_format: true,
            is_done: true,
            is_error: false,
        };

        let plan = plan_folder_export(&[c], dest_dir.path());
        assert_eq!(plan.write_count(), 0);
        assert_eq!(plan.conflict_count(), 1);
        assert!(matches!(
            plan.actions[0],
            PlanAction::ConflictStaleSource { id: 7, .. }
        ));
    }

    #[test]
    fn skips_non_done_error_and_unchanged_items() {
        let dest_dir = TestDir::new("skips");
        let queued = SaveCandidate {
            id: 1,
            orig_name: "queued.png",
            source_path: None,
            source_stamp: None,
            orig_bytes: b"abc",
            out_bytes: None,
            out_name: None,
            same_format: true,
            is_done: false,
            is_error: false,
        };
        let failed = SaveCandidate {
            id: 2,
            orig_name: "broken.png",
            source_path: None,
            source_stamp: None,
            orig_bytes: b"xyz",
            out_bytes: None,
            out_name: None,
            same_format: true,
            is_done: false,
            is_error: true,
        };
        let unchanged = done_candidate(3, "same.png", b"identical", b"identical", Some("same.png"), true);
        let ready = done_candidate(4, "good.png", b"larger-input", b"small", Some("good.png"), true);

        let plan = plan_folder_export(&[queued, failed, unchanged, ready], dest_dir.path());
        assert_eq!(plan.write_count(), 1);
        assert_eq!(plan.skip_count(), 3);
        assert!(matches!(plan.actions[0], PlanAction::SkipNotDone { id: 1, .. }));
        assert!(matches!(plan.actions[1], PlanAction::SkipNotDone { id: 2, .. }));
        assert!(matches!(plan.actions[2], PlanAction::SkipUnchanged { id: 3, .. }));
        assert!(matches!(plan.actions[3], PlanAction::Write { id: 4, .. }));
    }

    #[test]
    fn sanitizes_traversal_control_chars_and_leading_dots() {
        assert_eq!(sanitize_filename("../../etc/passwd.png"), "passwd.png");
        assert_eq!(sanitize_filename("dir\\sub\\..hidden.png"), "hidden.png");
        assert_eq!(sanitize_filename("bad\n\0name.png"), "badname.png");
        assert_eq!(sanitize_filename("..."), "image");
    }

    #[test]
    fn partial_failure_reports_all_errors_and_cleans_up_temp_files() {
        let dest_dir = TestDir::new("partial-fail");
        let good_dest = dest_dir.path().join("ok.png");
        let raced_dest = dest_dir.path().join("raced.png");
        let missing_dir_dest = dest_dir.path().join("does-not-exist").join("fail.png");

        // Simulate a file appearing between planning and execution.
        std::fs::write(&raced_dest, b"existing-race").expect("seed race file");

        let plan = SavePlan {
            actions: vec![
                PlanAction::Write {
                    id: 1,
                    dest: good_dest.clone(),
                    bytes: Arc::from(&b"ok-bytes"[..]),
                },
                PlanAction::Write {
                    id: 2,
                    dest: raced_dest.clone(),
                    bytes: Arc::from(&b"should-not-overwrite"[..]),
                },
                PlanAction::Write {
                    id: 3,
                    dest: missing_dir_dest,
                    bytes: Arc::from(&b"missing-parent"[..]),
                },
                PlanAction::SkipUnchanged {
                    id: 4,
                    name: "same.png".to_owned(),
                },
                PlanAction::ConflictOccupied {
                    id: 5,
                    dest: dest_dir.path().join("taken.png"),
                },
            ],
        };

        let report = execute_folder_export(&plan);
        assert_eq!(report.written.len(), 1);
        assert_eq!(report.skipped, 1);
        assert_eq!(report.conflicts.len(), 1);
        assert_eq!(report.failed.len(), 2);

        let summary = report.summary_line();
        assert!(summary.contains("Saved 1"), "{summary}");
        assert!(summary.contains("1 skipped"), "{summary}");
        assert!(summary.contains("1 conflict(s)"), "{summary}");
        assert!(summary.contains("2 failed"), "{summary}");
        assert!(summary.contains("raced.png"), "{summary}");
        assert!(summary.contains("fail.png"), "{summary}");

        assert_eq!(std::fs::read(&good_dest).unwrap(), b"ok-bytes");
        assert_eq!(std::fs::read(&raced_dest).unwrap(), b"existing-race");
        assert!(dest_dir.temp_leftovers().is_empty());
    }

    #[test]
    fn write_replace_atomic_replaces_existing_file_and_cleans_temp() {
        let dest_dir = TestDir::new("replace");
        let target = dest_dir.path().join("out.png");
        std::fs::write(&target, b"old-data").expect("seed old");

        write_replace_atomic(&target, b"new-data").expect("replace succeeds");
        assert_eq!(std::fs::read(&target).unwrap(), b"new-data");
        assert!(dest_dir.temp_leftovers().is_empty());
    }

    #[test]
    fn write_new_file_atomic_refuses_to_overwrite_existing() {
        let dest_dir = TestDir::new("new-atomic-refuse");
        let target = dest_dir.path().join("exists.png");
        std::fs::write(&target, b"original").expect("seed existing");

        let err = write_new_file_atomic(&target, b"clobber").expect_err("must reject occupied");
        assert!(err.contains("already exists"), "{err}");
        assert_eq!(std::fs::read(&target).unwrap(), b"original");
        assert!(dest_dir.temp_leftovers().is_empty());
    }
}
