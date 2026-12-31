//! DUEVIE: a server connected to by a name is known by its number too, to hold back a second save of
//! a file (`save_dialogs::saving`), and its key is checked as ever. Server: `fake.rs`, reached by
//! made-up names of the `config` in its own folder: no name is asked of the network.

use super::fake;
use crate::save_dialogs::saving::Saving;
use crate::sftp::{Server, Target};
use crate::source::Store;

/// A made-up key, no server's.
const ANOTHER_KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAICZmqgzxve/DNGiRQgqurmn1W9XZ3RNZju6f22TBRQiw";

/// Whether a save of a file of the server `host` holds back one by its number.
fn held(host: &str) -> bool {
    let mut saving = Saving::default();
    saving.begin(&format!("sftp://tester@{host}/"), "loop/a.jpg");
    saving.holds("sftp://tester@127.0.0.1/", "loop/a.jpg")
}

#[test]
fn a_server_by_its_name_and_by_its_number() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (server, world) = fake::start(&[]).await;
        let config = ["fake.test", "changed.test"].map(|host| format!("Host {host}\n    HostName 127.0.0.1\n"));
        std::fs::write(world.ssh.join("config"), config.concat()).unwrap();
        let size = async |host: &str| {
            let target = Target { host: host.into(), ..server.target.clone() };
            Store::Sftp(Server::with_ssh_dir(target, world.ssh.clone())).size("loop/a.jpg").await
        };
        assert!(!held("fake.test"), "before any connection");
        assert_eq!(size("fake.test").await, Ok(10));
        assert!(held("fake.test"), "not known by its number");

        // Another key than the one known: refused, and not a server connected to.
        std::fs::write(world.ssh.join("known_hosts"), format!("[127.0.0.1]:{} {ANOTHER_KEY}\n", server.target.port.unwrap())).unwrap();
        assert_eq!(size("changed.test").await.unwrap_err().0, "error-host-changed");
        assert!(!held("changed.test"));
    });
}
