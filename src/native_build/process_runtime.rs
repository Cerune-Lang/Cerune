//! Explicit subprocess link input and its saved, versioned requirements.
use super::archive;
use cerune_lang::codegen::x86_64::Target;
use serde_json::{Value, json};
use std::path::Path;
pub(crate) const POLICY: &str = "target-system-runtime+process-runtime-v1";
pub(super) struct Snapshot {
    pub name: &'static str,
    pub bytes: Vec<u8>,
    pub record: Value,
}
pub(crate) fn filename(t: Target) -> &'static str {
    match t {
        Target::X86_64PcWindowsMsvc => "process-runtime.lib",
        Target::X86_64UnknownLinuxGnu => "process-runtime.a",
    }
}
fn record(t: Target, source: &str, bytes: &[u8]) -> Value {
    json!({
     "schema":"cerune-native-process-runtime-v1","target":t.triple(),"linkage":"static",
     "required_abi":{"name":"cerune-process-v1","version":1,"report_words":32},
     "archive":{"path":filename(t),"source_path":source,"bytes":bytes.len(),"sha256":archive::hash(bytes),"validation":"archive-members-target-and-external-link"},
     "system_link_args":archive::rust_libraries(t),
     "configuration":{"schema":"cerune-process-v1","binding":"execution-time-json","embedded":false,
     "startup":{"marker":"--cerune-runtime-v1","option":"--process-config","delimiter":"--","recognition":"leading-marker-only"}},
     "linux_supervisor":{"required":t==Target::X86_64UnknownLinuxGnu,"bundled":false,"binding":"execution-time-json"},
     "executed_for_validation":false
    })
}
pub(super) fn snapshot(path: &Path, target: Target) -> Result<Snapshot, String> {
    let (source, bytes) = archive::read(path, target)?;
    let record = record(target, &source, &bytes);
    Ok(Snapshot {
        name: filename(target),
        bytes,
        record,
    })
}
pub(crate) fn validate(value: &Value, target: Target, bytes: &[u8]) -> Result<(), String> {
    let path = value["archive"]["source_path"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("missing process runtime input path")?;
    if *value != record(target, path, bytes) {
        return Err("invalid or inconsistent process runtime record/hash".into());
    }
    archive::validate(bytes, target)
}
pub(crate) fn guide(english: bool, enabled: bool) -> String {
    if !enabled {
        return String::new();
    }
    if english {
        "This executable statically links the subprocess runtime. The exact archive is preserved in build/ as a link input, not a dynamic library to install. At execution, pass --cerune-runtime-v1 --process-config <json> -- <program-arguments...>; combine --file-root <directory> before -- if file operations are also used. Without configuration, subprocess calls return Unconfigured. Build/release do not run children or embed the local JSON, registered executables, working directories or environment values. Linux additionally requires a separately supplied matching Cerune supervisor, explicitly named by linux_supervisor in the JSON. It is not bundled or resolved through PATH. These records identify inputs and requirements; hashes are not signatures or proof of implementation correctness.\n\n".into()
    } else {
        "この実行ファイルには子プロセスruntimeを静的リンクしています。build/には実際にリンクしたarchiveを保存しますが、実行時に配置する動的ライブラリではありません。実行時に --cerune-runtime-v1 --process-config <json> -- <プログラム引数...> を指定します。ファイル操作も使う場合は -- の前に --file-root <directory> を併記します。設定がなければ子プロセス操作はUnconfiguredを返します。build/releaseは子を起動せず、ローカルのJSON・登録先実行ファイル・作業ディレクトリ・環境値を埋め込みません。Linuxでは別途、対応するCerune監督を用意し、JSONのlinux_supervisorへパスを明示します。監督は同梱せず、PATHから探しません。記録は入力と必要条件を示し、ハッシュは署名や実装の正しさの証明ではありません。\n\n".into()
    }
}
