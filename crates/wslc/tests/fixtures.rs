//! Parsers checked against real wslc 3.0.5 output recorded in `fixtures/`.

use wslc::*;

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!("{}/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

#[test]
fn version() {
    let v = parse::version(&fixture("version.json")).unwrap();
    assert_eq!(v, Version(3, 0, 5, 0));
    assert!(v >= Version::MINIMUM);
    assert!(Version::parse("3.0.4").unwrap() < Version::MINIMUM);
}

#[test]
fn session_state() {
    assert_eq!(parse::session_state(&fixture("info-running.json"), "wslc-cli-alice").unwrap(), SessionState::Running);
    assert_eq!(parse::session_state(&fixture("info-running.json"), "WSLC-CLI-Alice").unwrap(), SessionState::Running);
    assert_eq!(parse::session_state(&fixture("info-running.json"), "wslc-cli-bob").unwrap(), SessionState::Stopped);
    assert_eq!(parse::session_state(&fixture("info-stopped.json"), "wslc-cli-alice").unwrap(), SessionState::Stopped);
}

#[test]
fn running_container() {
    let cs = parse::containers(&fixture("list-all-notrunc.jsonl")).unwrap();
    assert_eq!(cs.len(), 1);
    let c = &cs[0];
    assert_eq!(c.id, "cf6f6c5167a6a0511d7c5975b84accfa27e2d2bb294070500698694ccb5374d2");
    assert_eq!(c.name, "wslc-desktop-fixture");
    assert_eq!(c.image, "alpine:3.20");
    assert_eq!(c.state, ContainerState::Running);
    assert_eq!(
        c.ports,
        vec![PublishedPort { host_ip: "127.0.0.1".into(), host_port: 18080, container_port: 80, protocol: "tcp".into() }]
    );
}

#[test]
fn stopped_container_has_no_ports() {
    let cs = parse::containers(&fixture("list-all-stopped.jsonl")).unwrap();
    assert_eq!(cs[0].state, ContainerState::Exited);
    assert!(cs[0].status.starts_with("Exited (137)"));
    assert!(cs[0].ports.is_empty());
}

#[test]
fn empty_output_is_empty_list() {
    assert!(parse::containers("").unwrap().is_empty());
    assert!(parse::images("\r\n").unwrap().is_empty());
}

#[test]
fn ports_column_variants() {
    let ps = parse::published_ports("0.0.0.0:443->443/tcp, 80/tcp, [::1]:5353->53/udp");
    assert_eq!(ps.len(), 2);
    assert_eq!(ps[1].host_ip, "::1");
    assert_eq!(ps[1].protocol, "udp");
}

#[test]
fn images() {
    let is = parse::images(&fixture("images.jsonl")).unwrap();
    assert_eq!(is.len(), 1);
    assert_eq!(is[0].reference(), "alpine:3.20");
    assert_eq!(is[0].containers, Some(1));
    assert_eq!(is[0].size, "7.81MB");
}

#[test]
fn events() {
    let evs: Vec<_> = fixture("events.jsonl").lines().map(|l| parse::event(l).unwrap()).collect();
    let actions: Vec<_> = evs.iter().filter(|e| e.object == "container").map(|e| e.action.as_str()).collect();
    assert_eq!(actions, ["create", "start", "kill", "kill", "die", "stop", "destroy"]);
    assert_eq!(evs[0].name.as_deref(), Some("wslc-desktop-fixture"));
}

#[test]
fn error_from_stderr() {
    match parse::command_error(&fixture("remove-missing.stderr.txt"), "") {
        Error::Command { code, message } => {
            assert_eq!(code.as_deref(), Some("WSLC_E_CONTAINER_NOT_FOUND"));
            assert_eq!(message, "Container 'does-not-exist' not found.");
        }
        e => panic!("{e:?}"),
    }
}

#[test]
fn log_lines() {
    let l = parse::log_line(LogSource::Stderr, "2026-12-02T17:07:56.143398058Z err 1", true);
    assert_eq!(l.timestamp.as_deref(), Some("2026-12-02T17:07:56.143398058Z"));
    assert_eq!(l.text, "err 1");
    assert_eq!(parse::log_line(LogSource::Stdout, "a b", false).text, "a b");
}

#[test]
fn timestamps_are_normalized() {
    assert_eq!(parse::normalize_timestamp("2026-12-03T10:16:12.0131Z"), "2026-12-03T10:16:12.013100000Z");
    assert_eq!(parse::normalize_timestamp("2026-12-03T10:16:12Z"), "2026-12-03T10:16:12.000000000Z");
    assert_eq!(parse::normalize_timestamp("2026-12-03T10:16:12.013102940Z"), "2026-12-03T10:16:12.013102940Z");
    assert_eq!(parse::normalize_timestamp("not-a-time"), "not-a-time");
}

#[test]
fn stdout_and_stderr_backlog_is_ordered() {
    // As the two pipes deliver them: all of stdout, then all of stderr.
    let mut lines: Vec<LogLine> = fixture("logs-ts.stdout.txt")
        .lines()
        .map(|l| parse::log_line(LogSource::Stdout, l, true))
        .chain(fixture("logs-ts.stderr.txt").lines().map(|l| parse::log_line(LogSource::Stderr, l, true)))
        .collect();
    assert_eq!(lines.len(), 53);
    parse::sort_log_lines(&mut lines);
    assert!(lines.windows(2).all(|w| w[0].timestamp <= w[1].timestamp));
    // stderr lines are interleaved with stdout instead of trailing after it.
    let first_err = lines.iter().position(|l| l.source == LogSource::Stderr).unwrap();
    assert!(first_err < 10, "first stderr line at {first_err}");
    // Each stream keeps its own order. (Timestamps are when WSLC read each pipe, so
    // across streams microsecond-level order is the best available, not exact.)
    for (source, prefix, count) in [(LogSource::Stdout, "out ", 40), (LogSource::Stderr, "err ", 13)] {
        let nums: Vec<u32> = lines
            .iter()
            .filter(|l| l.source == source)
            .map(|l| l.text.strip_prefix(prefix).unwrap().parse().unwrap())
            .collect();
        assert_eq!(nums.len(), count);
        assert!(nums.windows(2).all(|w| w[0] < w[1]), "{source:?} out of order: {nums:?}");
    }
}

#[test]
fn split_command() {
    let ok = |s: &str| parse::split_command(s).unwrap();
    assert_eq!(ok("sleep 600"), ["sleep", "600"]);
    assert_eq!(ok("  sleep   600  "), ["sleep", "600"]);
    assert_eq!(ok(r#"sh -c "echo hi; sleep 600""#), ["sh", "-c", "echo hi; sleep 600"]);
    assert_eq!(ok(r#"sh -c 'echo "$HOME"'"#), ["sh", "-c", r#"echo "$HOME""#]);
    assert_eq!(ok(r#"echo "a \"b\" c""#), ["echo", r#"a "b" c"#]);
    assert_eq!(ok(r#"echo "C:\temp" '\n'"#), ["echo", r"C:\temp", r"\n"]);
    assert_eq!(ok(r"echo a\ b"), ["echo", "a b"]);
    assert_eq!(ok(r#"echo "" x"#), ["echo", "", "x"]);
    assert_eq!(ok(r#"echo 'it'\''s'"#), ["echo", "it's"]);
    assert_eq!(ok(r#"--flag="a b""#), ["--flag=a b"]);
    assert!(ok("   ").is_empty());
    assert!(parse::split_command(r#"echo "abc"#).unwrap_err().contains("double quote"));
    assert!(parse::split_command("echo 'abc").unwrap_err().contains("single quote"));
    assert!(parse::split_command(r"echo \").unwrap_err().contains("backslash"));
}

#[test]
fn run_args() {
    let spec = RunSpec {
        image: "nginx:alpine".into(),
        name: Some(" web ".into()),
        ports: vec!["8080:80".into(), "".into()],
        env: vec!["A=1".into()],
        volumes: vec![r"C:\site:/usr/share/nginx/html".into()],
        command: vec![],
    };
    assert_eq!(
        wslc::run_args(&spec),
        ["run", "--detach", "--name", "web", "--publish", "8080:80", "--env", "A=1", "--volume", r"C:\site:/usr/share/nginx/html", "nginx:alpine"]
    );
}

#[test]
fn exec_tty_args() {
    let cmd = wslc::parse::split_command("sh -c 'echo hi'").unwrap();
    assert_eq!(
        wslc::exec_tty_args("web", &cmd),
        ["exec", "--interactive", "--tty", "web", "sh", "-c", "echo hi"]
    );
}
