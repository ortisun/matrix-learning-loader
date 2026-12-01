use std::{
    env, fs, io,
    os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt},
    path::{Component, Path, PathBuf},
};
use terminal_local::Origin;
use tokio::net::UnixListener;
use uuid::Uuid;

pub struct Config {
    pub path: PathBuf,
    pub gateway_uid: u32,
    pub database: String,
    pub host: Uuid,
    pub origin: Origin,
}

impl Config {
    pub fn read() -> Result<Self, &'static str> {
        let allow_http = match env::var("LAB_TERMINAL_ALLOW_LOOPBACK_HTTP").as_deref() {
            Ok("true") => true,
            Ok("false") | Err(env::VarError::NotPresent) => false,
            _ => return Err("LAB_TERMINAL_ALLOW_LOOPBACK_HTTP must be true or false"),
        };
        let origin = Origin::parse(&required("LAB_TERMINAL_ORIGIN")?, allow_http)
            .map_err(|_| "invalid terminal origin")?;
        let host =
            Uuid::parse_str(&required("LAB_HOST_ID")?).map_err(|_| "invalid host identity")?;
        if host.is_nil() {
            return Err("host identity cannot be nil");
        }
        let gateway_uid = required("LAB_TERMINAL_GATEWAY_UID")?
            .parse()
            .map_err(|_| "invalid gateway UID")?;
        Ok(Self {
            path: PathBuf::from(required("LAB_TERMINAL_BROKER_SOCKET")?),
            gateway_uid,
            database: required("LAB_TERMINAL_BROKER_DATABASE_URL")?,
            host,
            origin,
        })
    }
}

fn required(name: &str) -> Result<String, &'static str> {
    env::var(name)
        .ok()
        .filter(|value| !value.is_empty())
        .ok_or("missing terminal broker configuration")
}

/// A stale socket is deliberately not removed at startup. Only the inode bound
/// by this process may be unlinked on orderly shutdown, in an operator-owned
/// directory which neither the gateway group nor other users can modify.
pub struct BoundSocket {
    pub listener: UnixListener,
    path: PathBuf,
    device: u64,
    inode: u64,
}

impl BoundSocket {
    pub fn bind(path: &Path) -> io::Result<Self> {
        if !path.is_absolute()
            || path
                .components()
                .any(|part| !matches!(part, Component::RootDir | Component::Normal(_)))
        {
            return Err(io::Error::other(
                "socket requires an absolute normalized path",
            ));
        }
        let parent = path
            .parent()
            .ok_or_else(|| io::Error::other("socket parent missing"))?;
        if parent.canonicalize()? != parent {
            return Err(io::Error::other("socket directory must be canonical"));
        }
        let metadata = fs::metadata(parent)?;
        // SAFETY: geteuid takes no arguments, changes no state and cannot fail.
        let owner = unsafe { libc::geteuid() };
        for ancestor in parent.ancestors().skip(1) {
            let ancestor = fs::metadata(ancestor)?;
            if !matches!(ancestor.uid(), 0) && ancestor.uid() != owner
                || (ancestor.mode() & 0o022 != 0 && ancestor.mode() & 0o1000 == 0)
            {
                return Err(io::Error::other(
                    "socket ancestor is writable by another principal",
                ));
            }
        }
        if !metadata.is_dir()
            || metadata.uid() != owner
            || metadata.mode() & 0o027 != 0
            || metadata.mode() & 0o300 != 0o300
        {
            return Err(io::Error::other(
                "socket directory must be private and owned by the broker",
            ));
        }
        // bind refuses any existing file or socket; never replace a path.
        let listener = UnixListener::bind(path)?;
        let metadata = fs::symlink_metadata(path)?;
        let bound = Self {
            listener,
            path: path.to_owned(),
            device: metadata.dev(),
            inode: metadata.ino(),
        };
        // The operator may use a shared group (and setgid directory) for access.
        // That group has no directory write permission; peer UID is still checked.
        fs::set_permissions(path, fs::Permissions::from_mode(0o660))?;
        Ok(bound)
    }
}

impl Drop for BoundSocket {
    fn drop(&mut self) {
        if let Ok(metadata) = fs::symlink_metadata(&self.path)
            && metadata.file_type().is_socket()
            && metadata.dev() == self.device
            && metadata.ino() == self.inode
        {
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Directory(PathBuf);

    impl Directory {
        fn new() -> Self {
            // Keep the local Unix socket path below platform sockaddr limits.
            let path = Path::new("/tmp")
                .canonicalize()
                .unwrap()
                .join(format!("matrix-broker-{}", Uuid::new_v4().simple()));
            fs::create_dir(&path).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
            Self(path)
        }
    }

    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = fs::remove_file(self.0.join("socket"));
            let _ = fs::remove_dir(&self.0);
        }
    }

    #[tokio::test]
    async fn bind_preserves_existing_paths_and_cleanup_only_removes_its_socket() {
        let directory = Directory::new();
        let path = directory.0.join("socket");
        fs::write(&path, b"operator-owned-existing-file").unwrap();
        assert!(BoundSocket::bind(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"operator-owned-existing-file");
        fs::remove_file(&path).unwrap();

        let socket = BoundSocket::bind(&path).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o660);
        assert!(BoundSocket::bind(&path).is_err());
        drop(socket);
        assert!(!path.exists());

        let socket = BoundSocket::bind(&path).unwrap();
        fs::remove_file(&path).unwrap();
        fs::write(&path, b"replacement-file").unwrap();
        drop(socket);
        assert_eq!(fs::read(&path).unwrap(), b"replacement-file");
    }

    #[tokio::test]
    async fn group_writable_socket_directory_is_rejected() {
        let directory = Directory::new();
        fs::set_permissions(&directory.0, fs::Permissions::from_mode(0o770)).unwrap();
        assert!(BoundSocket::bind(&directory.0.join("socket")).is_err());
        assert!(!directory.0.join("socket").exists());
    }
}
