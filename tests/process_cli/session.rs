use super::{ROUTES, Value, Workspace, json, registered_child};
use std::fs;

#[test]
fn failed_reservations_are_collectible_without_starting_a_child() {
    const SOURCE: &str = r#"
import "std:process" as p;
import "std:process::run" as sync;
import "std:process::task" as jobs;
import "std:process::session" as session;
import "std:task" as task;

fn collect(id: u64) -> void {
    print(jobs::wait(id));
    task::Poll::<p::Outcome>::Ready { value: result } = jobs::poll(id) else { return; };
    print(result.report.failure);
    print(result.stdout);
    print(result.stderr);
    print(jobs::wait(id));
}

request: = p::Request {
    target: "tool", arguments: array_repeat::<string>("", 0),
    stdin: array_repeat::<u8>(0u8, 0), stdout_limit: 48, stderr_limit: 16, timeout_ms: 1000,
};
"#;
    const BOTH: &str = r#"
print(sync::run(request).report.failure);
collect(jobs::start(request).id);
"#;
    const SESSION: &str = r#"
ticket: = session::start(request, 8u64, 100u64);
print(session::wait_line(ticket.id).state);
collect(ticket.id);
"#;
    let w = Workspace::new();
    let mut cfg = super::config(&w);
    let transfer = 3 * 4096 + 64;
    for (bytes, heap, allowed, session_only) in [
        (0, 256, 63, false), // Request validation takes precedence over both capacities.
        (0, 256, 64, false),
        (transfer - 1, 512, 64, false),
        (transfer + 8, 511, 64, false),
        (transfer + 7, 576, 64, true),
        (transfer + 8, 575, 64, true),
    ] {
        let failure = if allowed < 64 {
            "Reason{code: RequestLimit{}, phase: Validate{}}\n"
        } else {
            "Reason{code: OutputBudget{}, phase: Reserve{}}\n"
        };
        let result = format!("Ready{{}}\n{failure}[]\n[]\nUnknown{{}}\n");
        cfg["limits"]["output_bytes"] = json!(allowed);
        cfg["transfer_bytes"] = json!(bytes);
        w.put("budget.json", &cfg.to_string());
        let prefix = if session_only { "" } else { BOTH };
        // Reuse every whole slot. A leaked line or either output would prevent this.
        let count = heap / 8;
        let heap = heap.to_string();
        let entry = w.put(
            "budget.ceru",
            &format!(
                "{SOURCE}{prefix}{SESSION}print(array_len(array_repeat::<u8>(0u8, {count})));"
            ),
        );
        let mut expected = String::new();
        if !session_only {
            expected.push_str(failure);
            expected.push_str(&result);
        }
        expected.push_str(&format!("Unavailable{{}}\n{result}{count}\n"));
        for (route, flags) in ROUTES {
            let mut args = flags.to_vec();
            args.extend([
                "--process-config",
                "budget.json",
                "--array-heap-limit",
                &heap,
            ]);
            let out = w.cli(route, &entry, &args);
            assert!(
                out.status.success() && out.stderr.is_empty(),
                "{route} {args:?} {out:?}"
            );
            assert_eq!(
                String::from_utf8(out.stdout).unwrap(),
                expected,
                "{route} {args:?} {bytes}"
            );
        }
    }
}

#[test]
#[cfg_attr(
    target_os = "linux",
    ignore = "requires CERUNE_TEST_PROCESS_SUPERVISOR"
)]
fn startup_line_precedes_eof_and_final_collection() {
    let w = Workspace::new();
    let mut cfg = registered_child(&w);
    // Two captured streams, three transfer buffers and the first line including CRLF.
    cfg["transfer_bytes"] = json!(32 + 32 + 3 * 4096 + 10);
    w.put("session.json", &cfg.to_string());
    cfg["limits"]["output_bytes"] = json!(131072 + 32);
    cfg["transfer_bytes"] = json!(131072 + 32 + 3 * 4096 + 10);
    w.put("pressure.json", &cfg.to_string());
    let entry = w.put("session.ceru", include_str!("session.ceru"));
    let line = b"probe-id\r\n";
    let stdout = b"probe-id\r\nnext\ndone\n";
    let stderr = b"test-err";
    let complete = format!("Ready{{}}\nCode{{value: 7}}\n{stdout:?}\n{stderr:?}\n5\n");
    let expected = format!(
        "Ready{{}}\n{line:?}\nPending{{}}\nUnknown{{}}\n[]\ntrue\ntrue\n{complete}\
         Unknown{{}}\nUnknown{{}}\n[]\n\
         Unknown{{}}\n[]\nUnknown{{}}\n{complete}\
         true\ntrue\ntrue\ntrue\n\
         Unavailable{{}}\n[]\nReady{{}}\nCode{{value: 0}}\n{:?}\n[]\n5\n\
         Unavailable{{}}\n[]\nReady{{}}\nOutputBudget{{}}\n\
         true\nCancelled{{}}\n[]\nCancelled{{}}\ncollected\n",
        b"part"
    );
    for (route, flags) in ROUTES {
        let mut args = flags.to_vec();
        args.extend(["--process-config", "session.json"]);
        let plain = w.cli(route, &entry, &args);
        assert!(
            plain.status.success() && plain.stderr.is_empty(),
            "{plain:?}"
        );
        assert_eq!(plain.stdout, expected.as_bytes(), "{route} {flags:?}");
        let mut traced = args.clone();
        traced.extend(["--trace", "session.jsonl"]);
        let out = w.cli(route, &entry, &traced);
        assert!(
            out.status.success() && out.stderr.is_empty(),
            "{route} {flags:?} {out:?}"
        );
        assert_eq!(
            String::from_utf8(out.stdout).unwrap(),
            expected,
            "{route} {flags:?}"
        );
        let trace = w.0.join("session.jsonl");
        let log = fs::read_to_string(&trace).unwrap();
        fs::remove_file(trace).unwrap();
        for payload in ["DEMO", "probe-id", "test-err"] {
            assert!(!log.contains(payload));
            let bytes = serde_json::to_string(payload.as_bytes()).unwrap();
            assert!(!log.contains(bytes.trim_matches(['[', ']'])));
        }
        let events: Vec<Value> = log
            .lines()
            .map(|s| serde_json::from_str::<Value>(s).unwrap())
            .filter(|r| r["event"] == "task")
            .collect();
        assert_eq!(events[0]["operation"], "session.start");
        assert_eq!(events[1]["operation"], "session.wait_line");
        assert_eq!(events[1]["state"], "Ready");
        assert_eq!(events[1]["received"], 10);
        for key in ["node", "start", "end", "timeout_ms"] {
            assert_eq!(events[1][key], events[0][key]);
        }
        for op in ["session.wait_line", "session.close_stdin", "process.take"] {
            assert!(
                events
                    .iter()
                    .any(|r| r["operation"] == op && r["ticket"] == events[0]["ticket"])
            );
        }

        // The child still needs EOF when the parent exits. Teardown cancels it.
        traced.extend(["--", "abandon"]);
        let early = w.cli(route, &entry, &traced);
        assert!(
            early.status.success() && early.stderr.is_empty(),
            "{early:?}"
        );
        assert_eq!(early.stdout, format!("Ready{{}}\n{line:?}\n").as_bytes());
        let trace = w.0.join("session.jsonl");
        let last = fs::read_to_string(&trace)
            .unwrap()
            .lines()
            .map(|s| serde_json::from_str::<Value>(s).unwrap())
            .rfind(|r| r["event"] == "task")
            .unwrap();
        fs::remove_file(trace).unwrap();
        assert_eq!(last["operation"], "process.take");
        assert_eq!(last["discarded"], true);
        assert_eq!(last["state"], "Cancelled");

        // Keep the first complete line even when excess bytes arrive in the same read.
        // The pressure child fills stderr before writing its line and waiting for EOF.
        for (config, mode, expected) in [
            (
                "session.json",
                "tail",
                format!(
                    "Ready{{}}\n{line:?}\nReady{{}}\nOutputLimit{{}}\nTransfer{{channel: Stdout{{}}}}\n"
                ),
            ),
            (
                "session.json",
                "pressure",
                "Unavailable{}\n[]\ntrue\nReady{}\nRequestLimit{}\n".to_owned(),
            ),
            (
                "pressure.json",
                "pressure",
                format!(
                    "Ready{{}}\n{line:?}\ntrue\nReady{{}}\nCode{{value: 7}}\n{stdout:?}\n131072\n5\n"
                ),
            ),
        ] {
            let mut opts = flags.to_vec();
            opts.extend(["--process-config", config, "--", mode]);
            let out = w.cli(route, &entry, &opts);
            assert!(
                out.status.success() && out.stderr.is_empty(),
                "{route} {opts:?} {out:?}"
            );
            assert_eq!(
                String::from_utf8(out.stdout).unwrap(),
                expected,
                "{route} {opts:?}"
            );
        }
        // A failed transfer can retire the OS connection. Start each failure in its own CLI.
        for (mode, reason) in [
            ("session", "OutputLimit{}\nTransfer{channel: Stdout{}}"),
            ("late", "Timeout{}"),
        ] {
            let mut flags = args.clone();
            flags.extend(["--", mode]);
            let out = w.cli(route, &entry, &flags);
            assert!(
                out.status.success() && out.stderr.is_empty(),
                "{route} {flags:?} {out:?}"
            );
            assert_eq!(
                String::from_utf8(out.stdout).unwrap(),
                format!("Unavailable{{}}\n[]\nReady{{}}\n{reason}\n"),
                "{route} {flags:?}"
            );
        }
    }
}
