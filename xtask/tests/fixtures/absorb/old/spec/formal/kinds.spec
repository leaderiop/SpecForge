// The formal kinds absorb drops whole: a property.

property no_lost_entry "An entry is never lost" {
  property_type safety
  expression    """
    Once an entry is saved, it stays readable by its path until it is
    deleted by an explicit command.
  """
  scope         "entry store"
}
