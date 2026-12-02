//! Runs against the real wslc in the Default Session. Opt in with:
//! `cargo test -p wslc --features integration -- --test-threads=1`
#![cfg(feature = "integration")]

use wslc::*;

const NAME: &str = "wslc-desktop-it";

#[tokio::test(flavor = "multi_thread")]
async fn lifecycle() {
    let w = Wslc::locate().unwrap();
    assert!(w.version().await.unwrap() >= Version::MINIMUM);

    let mut pull = w.pull("alpine:3.20").unwrap();
    while pull.next().await.is_some() {}
    assert_eq!(pull.wait().await, Some(0));

    let _ = w.remove_container(NAME, true).await;
    let id = w
        .run(&RunSpec {
            image: "alpine:3.20".into(),
            name: Some(NAME.into()),
            ports: vec!["18081:80".into()],
            command: vec!["sh".into(), "-c".into(), "echo hello; sleep 300".into()],
            ..Default::default()
        })
        .await
        .unwrap();

    let c = w.containers().await.unwrap().into_iter().find(|c| c.id == id).unwrap();
    assert_eq!(c.state, ContainerState::Running);
    assert_eq!(c.ports[0].host_port, 18081);

    let mut logs = w.follow_logs(NAME, 10, false).unwrap();
    let first = tokio::time::timeout(std::time::Duration::from_secs(10), logs.next()).await.unwrap().unwrap();
    assert_eq!(first.text, "hello");
    drop(logs);

    assert_eq!(w.inspect(NAME).await.unwrap()["Id"], id.as_str());
    w.remove_container(NAME, true).await.unwrap();
    match w.remove_container(NAME, false).await {
        Err(Error::Command { code, .. }) => assert_eq!(code.as_deref(), Some("WSLC_E_CONTAINER_NOT_FOUND")),
        r => panic!("{r:?}"),
    }
}
