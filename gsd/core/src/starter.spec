// The project this repository builds, in GSD's terms (@gsd/core): what it is,
// what must work, its context and its limits. Replace each value with your own
// words, then run `specforge check`; `specforge gsd smart-entry` names the next
// steps.

spec "{project}" {
  version "{version}"
}

project this-project "{project}" {
  name        "{project}"
  what        "What this project is, in one sentence"
  core_value  "The one thing that must work when everything else is cut"
  context     "Who it is for, and why it is built now"
  constraints [
    { kind other what "A limit the work must respect" why "Why the limit holds" }
  ]
}
