use std::path::{Path, PathBuf};
use std::process::Command;

use crate::release_flow::BuildRecord;

const SCRIPT: &str = "deploy/linux/package-check.sh";

#[derive(Debug)]
pub(crate) struct Distribution {
    pub(crate) name: &'static str,
    pub(crate) images: &'static [&'static str],
    pub(crate) formats: &'static [Format],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Format {
    Deb,
    Rpm,
    Pacman,
    Archive,
}

impl Format {
    fn word(self) -> &'static str {
        match self {
            Self::Deb => "deb",
            Self::Rpm => "rpm",
            Self::Pacman => "pacman",
            Self::Archive => "archive",
        }
    }

    fn file(self, package: &str, id: &str, version: &str) -> String {
        match self {
            Self::Deb => format!("{package}_{version}_amd64.deb"),
            Self::Rpm => crate::linux_packages::rpm_name(package, version),
            Self::Pacman => crate::linux_packages::pacman_name(package, version),
            Self::Archive => format!("{id}-{version}-linux-x86_64.tar.gz"),
        }
    }
}

pub(crate) const DISTRIBUTIONS: &[Distribution] = &[
    Distribution {
        name: "Ubuntu 22.04",
        images: &[
            "mirror.gcr.io/library/ubuntu:22.04@sha256:b000e69a50ff940390233025e7a337fb8469b509e2334fa4d018ac30f3e18cdb",
            "public.ecr.aws/docker/library/ubuntu:22.04@sha256:b000e69a50ff940390233025e7a337fb8469b509e2334fa4d018ac30f3e18cdb",
            "docker.io/library/ubuntu:22.04@sha256:b000e69a50ff940390233025e7a337fb8469b509e2334fa4d018ac30f3e18cdb",
        ],
        formats: &[Format::Deb],
    },
    Distribution {
        name: "Debian 13",
        images: &[
            "mirror.gcr.io/library/debian:13@sha256:3cda3ca472ce45507a5109c6a3907093e24d9ae67d55954c9a07a45665dafba2",
            "public.ecr.aws/docker/library/debian:13@sha256:3cda3ca472ce45507a5109c6a3907093e24d9ae67d55954c9a07a45665dafba2",
            "docker.io/library/debian:13@sha256:3cda3ca472ce45507a5109c6a3907093e24d9ae67d55954c9a07a45665dafba2",
        ],
        formats: &[Format::Deb, Format::Archive],
    },
    Distribution {
        name: "Fedora 43",
        images: &["quay.io/fedora/fedora:43@sha256:71987689c4d39e994e4b1c113f62f6f623259fd975db876347bb012f9e9a2a25"],
        formats: &[Format::Rpm, Format::Archive],
    },
    Distribution {
        name: "AlmaLinux 10",
        images: &[
            "quay.io/almalinuxorg/almalinux:10@sha256:498b0b31dab82c3be22ac50efb8bf865adce85576495da20de8cedc48b29eec6",
        ],
        formats: &[Format::Rpm],
    },
    Distribution {
        name: "openSUSE Leap 16.0",
        images: &[
            "registry.opensuse.org/opensuse/leap:16.0@sha256:9c88da273b41600dfd12790849dfb198ddefed3a109eaf42ada944afb4282a9d",
        ],
        formats: &[Format::Rpm],
    },
    Distribution {
        name: "Arch Linux",
        images: &[
            "mirror.gcr.io/library/archlinux:base@sha256:375a401bb3c6376b37f40b6dfa25067db37ec78d0b7af67ae6315f43a0184a9d",
            "public.ecr.aws/docker/library/archlinux:base@sha256:375a401bb3c6376b37f40b6dfa25067db37ec78d0b7af67ae6315f43a0184a9d",
            "docker.io/library/archlinux:base@sha256:375a401bb3c6376b37f40b6dfa25067db37ec78d0b7af67ae6315f43a0184a9d",
        ],
        formats: &[Format::Pacman, Format::Archive],
    },
];

const USAGE: &str = "usage: cargo xtask linux-packages check <folder with build.json> [--shots <folder>]";

pub(crate) fn command(args: &[String]) -> Result<(), String> {
    let (folder, shots) = match args {
        [word, folder] if word == "check" => (PathBuf::from(folder), None),
        [word, folder, flag, shots] if word == "check" && flag == "--shots" => {
            (PathBuf::from(folder), Some(PathBuf::from(shots)))
        }
        _ => return Err(USAGE.to_owned()),
    };
    check(&folder, shots.as_deref())
}

fn record(folder: &Path) -> Result<BuildRecord, String> {
    let path = folder.join("build.json");
    let bytes = std::fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|error| format!("{}: {error}", path.display()))
}

pub(crate) fn runs(record: &BuildRecord) -> Result<Vec<(&'static Distribution, Format, String)>, String> {
    if record.platform != "linux-x86_64" {
        return Err(format!("{} {} is a build for {}, not for Linux", record.product, record.version, record.platform));
    }
    let product = crate::cross::product(&record.product)?;
    let package = crate::native::package_name(&product);
    let mut runs = Vec::new();
    for distribution in DISTRIBUTIONS {
        for format in distribution.formats {
            let file = format.file(package, product.id, &record.version);
            if !record.files.iter().any(|built| built.name == file) {
                return Err(format!("the build has no {file}"));
            }
            runs.push((distribution, *format, file));
        }
    }
    Ok(runs)
}

fn pulled(images: &[&'static str]) -> Option<&'static str> {
    for image in images {
        for attempt in 1..=2 {
            println!("==> docker pull {image} (attempt {attempt})");
            let pulled =
                Command::new("docker").args(["pull", "-q", image]).status().is_ok_and(|status| status.success());
            if pulled {
                return Some(image);
            }
        }
    }
    None
}

fn check(folder: &Path, shots: Option<&Path>) -> Result<(), String> {
    let record = record(folder)?;
    let product = crate::cross::product(&record.product)?;
    let package = crate::native::package_name(&product);
    let kind = if product.id == "toolbox" { "toolbox" } else { "ide" };
    let folder = std::fs::canonicalize(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let script = std::fs::canonicalize(SCRIPT).map_err(|error| format!("{SCRIPT}: {error}"))?;
    let script_dir = script.parent().ok_or("no folder")?;
    let shots = match shots {
        Some(shots) => shots.to_owned(),
        None => std::env::temp_dir().join(format!("zen-linux-checks-{}", product.id)),
    };
    std::fs::create_dir_all(&shots).map_err(|error| format!("{}: {error}", shots.display()))?;
    let shots = std::fs::canonicalize(&shots).map_err(|error| error.to_string())?;
    let mut results = Vec::new();
    for (distribution, format, file) in runs(&record)? {
        let shot =
            format!("{}-{}-{}.png", product.id, distribution.name.replace(' ', "-").to_lowercase(), format.word());
        println!("\n==> {} {}: {file} on {}", product.name, record.version, distribution.name);
        let started = std::time::Instant::now();
        let Some(image) = pulled(distribution.images) else {
            results.push((distribution.name, format.word(), false, 0));
            continue;
        };
        let status = Command::new("docker")
            .args(["run", "--rm", "--pull", "never", "-v"])
            .arg(format!("{}:/check:ro", folder.display()))
            .arg("-v")
            .arg(format!("{}:/script:ro", script_dir.display()))
            .arg("-v")
            .arg(format!("{}:/out", shots.display()))
            .args(["-e", &format!("FORMAT={}", format.word()), "-e", &format!("FILE={file}")])
            .args(["-e", &format!("PACKAGE={package}"), "-e", &format!("BINARY={}", product.binary)])
            .args(["-e", &format!("KIND={kind}"), "-e", &format!("VERSION={}", record.version)])
            .args(["-e", &format!("SHOT=/out/{shot}"), image, "sh", "/script/package-check.sh"])
            .status()
            .map_err(|error| format!("cannot run docker: {error}"))?;
        let took = started.elapsed().as_secs();
        results.push((distribution.name, format.word(), status.success(), took));
    }
    println!("\n==> {} {} on Linux distributions:", product.name, record.version);
    for (name, format, passed, took) in &results {
        println!(
            "  {:<22} {:<8} {} ({took} s)",
            name,
            format,
            if *passed { "installed, started, removed" } else { "FAILED" }
        );
    }
    let failed: Vec<String> =
        results.iter().filter(|result| !result.2).map(|result| format!("{} ({})", result.0, result.1)).collect();
    if failed.is_empty() { Ok(()) } else { Err(format!("the packages failed on {}", failed.join(", "))) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_image_is_pinned_by_its_digest_and_every_format_is_checked_on_its_systems() {
        for distribution in DISTRIBUTIONS {
            let digests: Vec<&str> = distribution
                .images
                .iter()
                .map(|image| image.split_once("@sha256:").unwrap_or_else(|| panic!("{image}")).1)
                .collect();
            assert!(digests.iter().all(|digest| *digest == digests[0]), "{}: one image everywhere", distribution.name);
            assert!(
                digests[0].len() == 64 && digests[0].chars().all(|c| c.is_ascii_hexdigit()),
                "{}",
                distribution.name
            );
            assert!(!distribution.images[0].starts_with("docker.io"), "Docker Hub only as the last resort");
        }
        let on = |format: Format| DISTRIBUTIONS.iter().filter(|d| d.formats.contains(&format)).count();
        assert_eq!((on(Format::Deb), on(Format::Pacman)), (2, 1));
        assert_eq!(on(Format::Rpm), 3, "Fedora, a RHEL rebuild and openSUSE");
        assert!(on(Format::Archive) >= 2, "the archive runs unpacked on more than one distribution");
    }

    #[test]
    fn the_runs_are_the_files_of_the_build() {
        let mut record = BuildRecord::new("toolbox", "toolbox", "Zen Toolbox", "0.3.18", String::new());
        record.platform = "linux-x86_64".to_owned();
        for name in [
            "zen-toolbox_0.3.18_amd64.deb",
            "zen-toolbox-0.3.18-1.x86_64.rpm",
            "zen-toolbox-0.3.18-1-x86_64.pkg.tar.zst",
            "toolbox-0.3.18-linux-x86_64.tar.gz",
        ] {
            record.files.push(crate::release_flow::BuiltFile {
                name: name.to_owned(),
                role: "package".to_owned(),
                size: 1,
                sha256: String::new(),
            });
        }
        let runs = runs(&record).unwrap();
        assert_eq!(runs.len(), DISTRIBUTIONS.iter().map(|d| d.formats.len()).sum::<usize>());
        assert!(runs.iter().any(|run| run.2 == "zen-toolbox-0.3.18-1.x86_64.rpm" && run.0.name == "Fedora 43"));
        record.files.pop();
        assert!(super::runs(&record).unwrap_err().contains("toolbox-0.3.18-linux-x86_64.tar.gz"));
        record.platform = "windows-x86_64".to_owned();
        assert!(super::runs(&record).is_err());
    }
}
