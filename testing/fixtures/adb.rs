//! Standalone UI test fixture. Only the generated counter app is available.
use std::{env, fs};

fn main() {
    let command = env::args().skip(1).collect::<Vec<_>>().join(" ");
    if command == "devices -l" {
        println!("List of devices attached\nfixture\tdevice model:Fixture");
        return;
    }
    let command = command.strip_prefix("-s fixture ").unwrap();
    let value: u32 = fs::read_to_string("count")
        .unwrap_or_default()
        .parse()
        .unwrap_or_default();
    if command.starts_with("exec-out ") && command.contains("uiautomator dump") {
        println!(
            r#"<hierarchy>
            <node package="dev.birlinn.clicks.dev" class="android.widget.Button"
                  content-desc="Add one" bounds="[0,60][80,100]"/>
            <node package="dev.birlinn.clicks.dev" class="android.view.View"
                  text="Count · {value}" bounds="[0,0][80,60]"/>
            </hierarchy>"#
        );
    } else if command == "shell dumpsys window InputMethod" {
        // No keyboard is up.
    } else {
        assert!(command.contains("dev.birlinn.clicks.dev/dev.birlinn.host.BirlinnActivity"));
        if command.starts_with("shell am start") {
            fs::write("count", "0").unwrap();
        } else if command.ends_with(" && input tap 40 80") {
            fs::write("count", (value + 1).to_string()).unwrap();
        } else {
            assert!(command.starts_with("shell dumpsys window") && !command.contains("&&"));
        }
    }
}
