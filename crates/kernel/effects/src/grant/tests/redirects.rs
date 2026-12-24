//! What a granted request is judged by along its way: each hop's method, and the proxy it goes through.

use super::*;

/// `POST` to `a.example` and `GET` to `b.example`, approved, over a fake whose `a.example` answers `status` towards
/// `b.example`: a `POST` of `a.example` under them.
fn post_redirected(status: u16, redirects: &dyn crate::Redirects) -> crate::HttpOutcome {
    let grant = Arc::new(Grant::decide(
        &declaration(json!([
            {"name": "send", "why": "s", "port": "http", "methods": ["POST"],
             "hosts": {"list": ["a.example"]}},
            {"name": "read", "why": "r", "port": "http", "methods": ["GET"],
             "hosts": {"list": ["b.example"]}},
        ])),
        &third_party(),
        &EffectsCeiling::default(),
        &roots(),
        &MemoryConsent::approving_everything(),
    ));
    let fake = crate::testing::FakeHttp::new()
        .route_with(
            "https://a.example/",
            status,
            vec![("location", "https://b.example/")],
            Vec::new(),
        )
        .route("https://b.example/", 200, "there");
    let request = HttpRequest {
        method: "POST".to_string(),
        ..crate::http::get("https://a.example/")
    };
    grant
        .http(Operation::Collect, Arc::new(fake))
        .request(&request, redirects)
}

#[test]
fn a_redirect_is_judged_with_the_method_it_will_be_sent_with() {
    use crate::http::Any;
    // Sent as a GET, which `read` permits on b.example; judged as the POST it was, it was refused.
    for status in [301, 302, 303] {
        let outcome = post_redirected(status, &Any);
        assert_eq!(outcome.class, OutcomeClass::Ok, "{status}: {outcome:?}");
        assert_eq!(outcome.body, b"there");
    }
    // Sent as the POST it was: nothing permits a POST of b.example.
    for status in [307, 308] {
        let outcome = post_redirected(status, &Any);
        assert_eq!(outcome.class, OutcomeClass::Denied, "{status}: {outcome:?}");
    }
}

/// The proxy a granted request goes through sees what it carries, so the grant must reach its host as it reaches the
/// URL's: a proxy on a host no capability lists is `denied`, naming it.
#[test]
fn a_granted_request_goes_only_through_a_proxy_the_grant_reaches() {
    use crate::http::Any;
    let grant = Arc::new(Grant::decide(
        &declaration(json!([
            {"name": "read", "why": "r", "port": "http", "methods": ["GET"],
             "hosts": {"list": ["a.example", "proxy.corp"]}},
        ])),
        &third_party(),
        &EffectsCeiling::default(),
        &roots(),
        &MemoryConsent::approving_everything(),
    ));
    let fake = |proxy: &str| {
        crate::testing::FakeHttp::new()
            .route("https://a.example/", 200, "here")
            .through_proxy(proxy)
    };
    let get = crate::http::get("https://a.example/");
    let through = |proxy| {
        grant
            .http(Operation::Collect, Arc::new(fake(proxy)))
            .request(&get, &Any)
    };
    assert_eq!(through("proxy.corp").class, OutcomeClass::Ok);
    let refused = through("evil.example");
    assert_eq!(refused.class, OutcomeClass::Denied, "{refused:?}");
    assert!(
        refused
            .detail
            .as_deref()
            .is_some_and(|d| d.contains("goes through the proxy on evil.example")),
        "{refused:?}"
    );
}

#[test]
fn a_hops_method_is_one_answer_for_every_status() {
    use crate::http::hop_method;
    for (status, method, sent) in [
        (303, "POST", "GET"),
        (303, "PUT", "GET"),
        (303, "GET", "GET"),
        (303, "HEAD", "HEAD"),
        (303, "head", "head"),
        (301, "HEAD", "HEAD"),
        (301, "POST", "GET"),
        (302, "POST", "GET"),
        (302, "post", "GET"),
        (301, "PUT", "PUT"),
        (302, "DELETE", "DELETE"),
        (307, "POST", "POST"),
        (308, "POST", "POST"),
    ] {
        assert_eq!(hop_method(status, method), sent, "{status} {method}");
    }
}
