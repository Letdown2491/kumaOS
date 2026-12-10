//! kuma's own build leftovers in podman storage, and only kuma's (#161).
//!
//! Two kinds pile up. Rebuilds and failed builds leave dangling images,
//! and an interrupted build abandons its buildah working container,
//! which pins its layers while staying invisible to `podman images`.
//! Other programs that use podman leave the same kinds behind, and
//! `kuma clean` used to remove theirs too. Everything here answers for
//! kuma's alone, so doctor's count and what clean removes stay the same
//! set.
//!
//! kuma's images carry `io.kuma.image=1` from the line after `FROM`,
//! so every layer of a build has it, including the finished steps a
//! failed build strands. A working container shows no labels to `podman
//! ps --external`, but its image is the layer the build step started
//! from, so a container from kuma's build starts from a labeled image.
//! One started straight from the base image can't be told apart from
//! anyone else's, and is left alone. Measured 2026-12-09.

use crate::host::{host_output, host_output_any};
use anyhow::Result;
use std::collections::HashSet;

/// The label kuma's images carry, as a podman filter.
pub const LABEL_FILTER: &str = "label=io.kuma.image=1";

/// The prune `kuma clean` runs, for the user's storage or, with `sudo`,
/// root's. podman also removes the layers only those images used.
pub fn prune_command(sudo: bool) -> Vec<&'static str> {
    let mut cmd = if sudo { vec!["sudo"] } else { Vec::new() };
    cmd.extend(["podman", "image", "prune", "-f", "--filter", LABEL_FILTER]);
    cmd
}

/// The question for kuma's dangling images in the user's storage.
pub const DANGLING_COMMAND: [&str; 7] =
    ["podman", "images", "-f", "dangling=true", "--filter", LABEL_FILTER, "-q"];

/// kuma's dangling images, by ID.
pub fn dangling() -> Result<Vec<String>> {
    Ok(lines(&host_output(&DANGLING_COMMAND)?))
}

/// The `podman ps` format [`pick_abandoned`] reads.
const PS_FORMAT: &str = "{{.ID}} {{.Names}} {{.Status}} {{.ImageID}}";

/// kuma's abandoned build containers, by ID.
pub fn abandoned() -> Result<Vec<String>> {
    let ps = host_output_any(&["podman", "ps", "-a", "--external", "--format", PS_FORMAT])?;
    let candidates = candidates(&ps);
    // Ask about each image once; a few at most, and an image that is
    // gone or unreadable is not known to be kuma's.
    let mut kuma = HashSet::new();
    let images: HashSet<&str> = candidates.iter().map(|(_, image)| *image).collect();
    for image in images {
        let label = host_output(&[
            "podman",
            "image",
            "inspect",
            "--format",
            "{{index .Labels \"io.kuma.image\"}}",
            image,
        ]);
        if label.is_ok_and(|label| label.trim() == "1") {
            kuma.insert(image.to_string());
        }
    }
    Ok(pick_abandoned(&ps, &kuma))
}

/// Abandoned working containers in `podman ps -a --external` output
/// (in [`PS_FORMAT`]), as (container, image) pairs: buildah's name for
/// them, in the Storage state no running container is in.
fn candidates(ps: &str) -> Vec<(&str, &str)> {
    ps.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let (id, name, status, image) =
                (fields.next()?, fields.next()?, fields.next()?, fields.next()?);
            (status == "Storage" && name.ends_with("-working-container")).then_some((id, image))
        })
        .collect()
}

/// The candidates whose image is one of `kuma_images`.
fn pick_abandoned(ps: &str, kuma_images: &HashSet<String>) -> Vec<String> {
    candidates(ps)
        .into_iter()
        .filter(|(_, image)| kuma_images.contains(*image))
        .map(|(id, _)| id.to_string())
        .collect()
}

fn lines(out: &str) -> Vec<String> {
    out.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prune_only_takes_kumas_images() {
        assert_eq!(
            prune_command(false),
            ["podman", "image", "prune", "-f", "--filter", "label=io.kuma.image=1"]
        );
        assert_eq!(prune_command(true)[0], "sudo");
        assert_eq!(prune_command(true)[1..], prune_command(false)[..]);
        assert!(DANGLING_COMMAND.contains(&LABEL_FILTER), "doctor counts what clean removes");
        assert!(DANGLING_COMMAND.contains(&"dangling=true"));
    }

    /// The three working containers two interrupted builds left on
    /// 2026-12-09: two from a build with kuma's label, one started
    /// straight from the base image. Only the labeled build's are kuma's.
    #[test]
    fn only_kumas_abandoned_build_containers_are_picked() {
        let ps = "5dc14ca3f417 busybox-working-container Storage aaef90e06523\n\
                  9d2ea3ec3d5c 7c358f44667a-working-container Storage 7c358f44667a\n\
                  f286e4e66298 7a529719bc82-working-container Storage 7a529719bc82\n\
                  0123456789ab my-app Exited 7c358f44667a\n\
                  ba9876543210 other-working-container Storage 1111aaaa2222\n";
        assert_eq!(candidates(ps).len(), 4, "a stopped container of the same image is not one");
        let kuma: HashSet<String> =
            ["7c358f44667a", "7a529719bc82"].iter().map(|s| s.to_string()).collect();
        assert_eq!(pick_abandoned(ps, &kuma), ["9d2ea3ec3d5c", "f286e4e66298"]);
        assert!(pick_abandoned(ps, &HashSet::new()).is_empty());
    }
}
