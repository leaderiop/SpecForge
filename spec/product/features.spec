requirement FEATURE-104 "Product Surface Access" {
  category "Feature"
  tier     v1
  text     """
    Product queries and validation have no CLI commands or MCP tools
    to expose them to users and agents.

    CLI commands declared in the manifest surfaces field are
    auto-promoted to MCP tools, which always answer in JSON; one-hop
    navigation is core's query. All surfaces have typed input/output
    schemas (ADR 0011).
  """
}

requirement FEATURE-105 "Product Validation Rules" {
  category "Feature"
  tier     v1
  text     """
    Without domain-specific validation, the compiler cannot detect
    product-level quality issues like unreferenced entities, dependency
    cycles, lifecycle inconsistencies, or invalid field values.

    Declarative validation rules across the severity ladder detect
    structural and semantic quality issues (the rule inventory is the
    manifest's, not this prose's).
    Each rule uses the declarative pattern engine with full diagnostic
    code traceability.
  """
}

requirement FEATURE-099 "Graph Diff and Comparison" {
  category "Feature"
  tier     v2
  text     """
    No way to compare the product graph over time between builds or
    sprints.

    Graph diff query compares two compiler snapshots and returns
    structural changes plus status field changes. Snapshots stored
    with configurable retention (default 50).
  """
}

requirement FEATURE-101 "Product Graph Rendering" {
  category "Feature"
  tier     v1
  text     """
    Product entities have no specification for how they appear in the
    Graph Protocol JSON output produced by specforge export.

    Product entities render as standard graph nodes with kind, id, fields,
    and edges in all export formats (context, graph, brief). Rendering
    follows the core graph protocol schema with no product-specific
    renderer — the core emitter handles all entity kinds uniformly.
  """
}
