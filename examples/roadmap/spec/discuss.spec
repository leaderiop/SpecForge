decision D-01 "Pre-orders open online before retail" {
  text      "Pre-orders open on our own store six weeks before the retail sell-in"
  rationale "Retail partners want proof of demand, and the pre-order numbers become the sell-in deck's main argument"
  outcome   pending
  origin    project
}

decision D-02 "One dial, no app and no account" {
  text      "The lamp is set with its dial alone; there is no app and no account"
  rationale "Smart lamps hide basic controls behind an app, which is the pain the lamp answers"
  outcome   pending
  origin    project
}

context 03-CONTEXT "Pre-orders open context" {
  phase              v1.0/03
  gathered           2026-08-01
  boundary           "The store page takes pre-orders with a confirmed ship week and the newsletter announces them. Retail is a later milestone."
  discretion         ["The wording of the newsletter's subject line"]
  specifics          "The ship week shown must be the one logistics confirms"
  canonical_refs     [
    { topic "No external specs — requirements are fully captured in decisions above" paths [] }
  ]
  reusable_assets    ["The press kit's day-to-evening clip"]
  patterns           ["Pre-orders open online before retail"]
  integration_points ["The logistics plan gives the ship week the store page shows"]
}

decision D-01 "Pre-orders close at 80% of the first run" {
  phase  v1.0/03
  area   "Stock"
  text   "Pre-orders close by themselves at 80% of the confirmed first production run, so the ship week never slips"
  origin context
}

decision D-02 "The newsletter goes out the day pre-orders open" {
  phase  v1.0/03
  area   "Announcement"
  text   "The newsletter announces the pre-orders on the morning they open, not before"
  origin context
}

deferred_idea DI1 "A retail display stand" {
  phase  v1.0/03
  origin discussion
  text   "A counter stand that shows the daylight shift in stores"
  why    "v2, RETAIL-01"
}

discussion 03-DISCUSSION-LOG "Pre-orders open discussion" {
  phase   v1.0/03
  entries [
    {
      area    "Stock"
      options ["Close at 80% of the first run", "Take every pre-order and move the ship week"]
      chosen  "Close at 80% of the first run"
      mode    interactive
    }
    {
      area    "Announcement"
      options ["The day pre-orders open", "A teaser a week before"]
      chosen  "The day pre-orders open"
      mode    interactive
    }
  ]
}
