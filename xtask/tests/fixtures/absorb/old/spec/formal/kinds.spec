// The formal kinds absorb drops whole: a property, an axiom, a protocol, a process, and a refinement (its two ends
// must be behaviors, so both name the fixture's one behavior).

property no_lost_entry "An entry is never lost" {
  property_type safety
  expression    """
    Once an entry is saved, it stays readable by its path until it is
    deleted by an explicit command.
  """
  scope         "entry store"
}

axiom durable_disk "The disk keeps what it acknowledged" {
  expression    "an acknowledged write survives a restart"
  justification "The store writes through to a journaled file system."
}

protocol save_handshake "Save handshake" {
  alphabet      ["save_requested", "entry_saved"]
  states        ["idle", "saving"]
  initial_state "idle"
  transitions   ["idle -> save_requested -> saving", "saving -> entry_saved -> idle"]
}

process entry_lifecycle "Entry lifecycle" {
  alphabet      ["entry_saved", "entry_deleted"]
  states        ["absent", "stored"]
  initial_state "absent"
}

refinement write_entry_refined "Writing an entry refines itself" {
  abstract_entity write_entry
  concrete_entity write_entry
}
