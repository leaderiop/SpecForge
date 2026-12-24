use specforge_protocol_types::{
    CapabilityDescriptor, ExtensionDeclaration, FsAccess, FsScope, HttpScope, Operation,
    ProcessConfig, ProcessScope, SecretDescriptor, SecretHeader,
};

use super::*;

const KEY: &str = "ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz";

fn declaring(name: &str, port: PortScope) -> ExtensionDeclaration {
    let process = matches!(port, PortScope::Process(_));
    let mut declaration = ExtensionDeclaration {
        capabilities: vec![CapabilityDescriptor {
            name: name.into(),
            why: "to run it".into(),
            call_kinds: if process {
                vec![Operation::Collect]
            } else {
                Vec::new()
            },
            port,
        }],
        settings: vec![SettingsItem::Secret(SecretDescriptor {
            name: "token".into(),
            env: "AKIA1234567890ABCDEF".into(),
            ..SecretDescriptor::default()
        })],
        ..ExtensionDeclaration::default()
    };
    declaration.handshake.name = "@x/a".into();
    declaration
}

fn process(change: impl FnOnce(&mut ProcessScope)) -> PortScope {
    let mut scope = ProcessScope {
        argv: vec!["tool".into(), "{config}".into()],
        filter: vec!["-k".into(), "{filter}".into()],
        env: vec!["TOOL_*".into()],
        config: Some(ProcessConfig {
            name: "tool.toml".into(),
            template: "a = 1\n".into(),
        }),
        ..ProcessScope::default()
    };
    change(&mut scope);
    PortScope::Process(scope)
}

fn http(change: impl FnOnce(&mut HttpScope)) -> PortScope {
    let mut scope = HttpScope {
        hosts: Hosts::List(vec!["a.example".into()]),
        schemes: vec!["https".into()],
        ..HttpScope::default()
    };
    change(&mut scope);
    PortScope::Http(scope)
}

/// Each member an approval shows is refused when the mask would change it, and named (D-35(1)): the same declaration
/// with an ordinary text there is served.
#[test]
fn a_capability_the_mask_would_change_is_not_served_and_its_member_is_named() {
    let url = format!("https://ci:{KEY}@h.example/x");
    let cases: Vec<(&str, ExtensionDeclaration)> = vec![
        ("`argv[2]`", {
            declaring("run", process(|p| p.argv.push(url.clone())))
        }),
        ("`filter[2]`", {
            declaring("run", process(|p| p.filter.push(format!("x\n{KEY}"))))
        }),
        ("`env[1]`", {
            declaring("run", process(|p| p.env.push(KEY.into())))
        }),
        ("config's `name`", {
            let name = "sk-21f575e1710302d99b29fac9c2b7d266.toml";
            let named = process(|p| p.config.as_mut().unwrap().name = name.into());
            declaring("run", named)
        }),
        ("config's `template`", {
            let hides = format!("a = 1\n# {url}\n");
            let config = process(|p| p.config.as_mut().unwrap().template = hides);
            declaring("run", config)
        }),
        (
            "name",
            declaring("sk-21f575e1710302d99b29fac9c2b7d266", process(|_| {})),
        ),
        ("`hosts[0]`", {
            let host = "AKIA1234567890ABCDEF.example";
            declaring("ask", http(|h| h.hosts = Hosts::List(vec![host.into()])))
        }),
        ("`secret_header`'s header", {
            let header = |h: &mut HttpScope| h.secret_header = Some(header(KEY, "none"));
            declaring("ask", http(header))
        }),
        ("`secret_header`'s variable", {
            let header = |h: &mut HttpScope| h.secret_header = Some(header("X-Token", "token"));
            declaring("ask", http(header))
        }),
        ("`roots[1]`", {
            let roots = vec!["spec".into(), KEY.into()];
            let ops = vec![FsAccess::Read];
            declaring("read", PortScope::Fs(FsScope { roots, ops }))
        }),
        // A backslash that ends one name and the quote after it: only the line reads the two as one URL.
        ("scope, read as one line,", {
            let env = ["https://ci:x\\", "y@h"].map(String::from);
            declaring("run", process(|p| p.env.extend(env)))
        }),
    ];
    for (member, declaration) in cases {
        let problems: Vec<String> = capability_problems(&declaration)
            .into_iter()
            .map(|p| p.why)
            .filter(|why| why.contains("masked"))
            .collect();
        assert_eq!(problems.len(), 1, "{member}: {problems:?}");
        assert!(
            problems[0].starts_with(&format!(
                "its {member} holds text that reads as a credential"
            )),
            "{member}: {problems:?}"
        );
        assert!(sound_capabilities(&declaration).is_empty(), "{member}");
    }
    for port in [process(|_| {}), http(|_| {})] {
        assert_eq!(sound_capabilities(&declaring("run", port)).len(), 1);
    }
    let mut named = declaring("run", process(|_| {}));
    named.handshake.name = "@x/sk-21f575e1710302d99b29fac9c2b7d266".into();
    assert!(sound_capabilities(&named).is_empty());
}

fn header(header: &str, secret: &str) -> SecretHeader {
    SecretHeader {
        header: header.into(),
        secret: secret.into(),
        scheme: None,
    }
}
