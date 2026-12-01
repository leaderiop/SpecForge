# Model output formats

Every example on this page is real output of `specforge model`, in a project made with
`specforge init --extensions @gsd/core` (which loads `@specforge/checks` and `@gsd/core`), selecting two `@gsd/core`
kinds:

```bash
specforge model --kinds milestone,phase --format <FORMAT>
```

The field level is the default, `keys`. Note what the selection does: `phase`'s `requirements` field is listed, but
the `PhaseRequirements` relationship is not drawn, because `requirement` is not selected; the same holds for
`milestone`'s `workstream`. A relationship between two selected kinds (`PhaseMilestone`) is drawn from both ends.

## Markdown (default)

For a terminal and for an AI agent: a short preamble on how to read the model, an extension table, then each kind's
fields and relationships.

````markdown
# Logical Data Model

## How to read this model

This document describes the **schema** of a SpecForge project — the entity kinds
(analogous to database tables), their fields (columns), and the relationships
(foreign keys) between them. It does NOT show actual entity instances. Entity
kinds and fields are declared by SpecForge extensions. Relationships have
cardinality: 1:1 (one-to-one), 1:N (one-to-many), N:1 (many-to-one), or
N:M (many-to-many).

## Extensions

| Extension | Version | Entity Kinds | Edge Types |
|-----------|---------|-------------|------------|
| @specforge/checks | 1.0.0 | 0 | 0 |
| @gsd/core | 1.1.0 | 2 | 2 |

## @gsd/core

### milestone

| Field | Type | Required | Contribution | Source | Description |
|-------|------|----------|--------------|--------|-------------|
| id | string | yes |  |  |  |
| workstream | reference(workstream) | no | MilestoneWorkstream -> workstream |  | the workstream that scopes it; absent outside one (upstream: the workstream directory that holds its state) |

**Relationships:**
- milestone <--(PhaseMilestone)-- phase [N:1]

### phase

| Field | Type | Required | Contribution | Source | Description |
|-------|------|----------|--------------|--------|-------------|
| id | string | yes |  |  |  |
| depends_on | reference_list(phase) | no | PhaseDependsOn -> phase |  | Depends on |
| goal | string | yes |  |  | Goal |
| milestone | reference(milestone) | yes | PhaseMilestone -> milestone |  | the section it sits in |
| requirements | reference_list(requirement) | no | PhaseRequirements -> requirement |  | Requirements; the requirement reads its phase back as `phase` |
| slug | string | yes |  |  | directory NN-slug |
| success_criteria | string_list | yes |  |  | Success Criteria (2 to 5, gsd/W103) |

**Relationships:**
- phase --(PhaseDependsOn)--> phase [N:M]
- phase --(PhaseMilestone)--> milestone [N:1]

2 entity kinds, 2 edge types across 2 extensions.
````

## Mermaid (`erDiagram`)

Extensions are separated by `%%` comments (Mermaid has no namespaces).

```mermaid
erDiagram

    %% @gsd/core

    milestone {
        string id PK
        reference workstream FK "MilestoneWorkstream -> workstream | the workstream that scopes it; absent outside one (upstream: the workstream directory that holds its state)"
    }
    phase {
        string id PK
        reference_list depends_on FK "PhaseDependsOn -> phase | Depends on"
        string goal "Goal"
        reference milestone FK "PhaseMilestone -> milestone | the section it sits in"
        reference_list requirements FK "PhaseRequirements -> requirement | Requirements; the requirement reads its phase back as `phase`"
        string slug "directory NN-slug"
        string_list success_criteria "Success Criteria (2 to 5, gsd/W103)"
    }

    %% Relationships

    phase }o--o{ phase : "PhaseDependsOn"
    phase }o--|| milestone : "PhaseMilestone"
```

| Cardinality | Mermaid |
|-------------|---------|
| 1:1 | `\|\|--\|\|` |
| 1:N | `\|\|--o{` |
| N:1 | `}o--\|\|` |
| N:M | `}o--o{` |

## DOT (Graphviz)

Each extension is a dashed cluster in its declared `theme_color`; each kind's header uses the colour its declaration
gives (`dot_color`), else the extension's. `@gsd/core` declares neither, so both are the default grey. Required fields
are bold; reference fields show `-> target`.

```dot
digraph model {
  rankdir=LR;
  node [shape=none, fontname="Helvetica"];
  edge [fontname="Helvetica", fontsize=10];

  subgraph cluster_gsd_core {
    label="@gsd/core";
    style=dashed;
    color="#95a5a6";

    milestone [label=<
      <table border="1" cellborder="0" cellspacing="0">
        <tr><td bgcolor="#95a5a6" colspan="5"><font color="white"><b>milestone</b></font></td></tr>
        <tr><td align="left"><b>id</b></td><td>string</td><td>PK</td><td></td><td></td></tr>
        <tr><td align="left">workstream</td><td>reference</td><td>-&gt; workstream</td><td><i>MilestoneWorkstream -&gt; workstream</i></td><td></td></tr>
      </table>
    >];

    phase [label=<
      <table border="1" cellborder="0" cellspacing="0">
        <tr><td bgcolor="#95a5a6" colspan="5"><font color="white"><b>phase</b></font></td></tr>
        <tr><td align="left"><b>id</b></td><td>string</td><td>PK</td><td></td><td></td></tr>
        <tr><td align="left">depends_on</td><td>reference_list</td><td>-&gt; phase</td><td><i>PhaseDependsOn -&gt; phase</i></td><td></td></tr>
        <tr><td align="left"><b>goal</b></td><td>string</td><td></td><td></td><td></td></tr>
        <tr><td align="left"><b>milestone</b></td><td>reference</td><td>-&gt; milestone</td><td><i>PhaseMilestone -&gt; milestone</i></td><td></td></tr>
        <tr><td align="left">requirements</td><td>reference_list</td><td>-&gt; requirement</td><td><i>PhaseRequirements -&gt; requirement</i></td><td></td></tr>
        <tr><td align="left"><b>slug</b></td><td>string</td><td></td><td></td><td></td></tr>
        <tr><td align="left"><b>success_criteria</b></td><td>string_list</td><td></td><td></td><td></td></tr>
      </table>
    >];
  }
  phase -> phase [label="PhaseDependsOn\n[N:M]"];
  phase -> milestone [label="PhaseMilestone\n[N:1]"];
}
```

## JSON

The model itself: extensions with their counts, entities with their fields, relationships with their cardinality.
It is not `specforge schema` (the Graph Protocol schema the model is built from). A kind that declares a `dot_color`
carries it here too.

```json
{
  "schema_version": "1.0.0",
  "extensions": [
    {
      "name": "@specforge/checks",
      "version": "1.0.0",
      "entity_count": 0,
      "edge_count": 0
    },
    {
      "name": "@gsd/core",
      "version": "1.1.0",
      "entity_count": 2,
      "edge_count": 2
    }
  ],
  "entities": [
    {
      "name": "milestone",
      "extension": "@gsd/core",
      "fields": [
        {
          "name": "id",
          "field_type": "string",
          "required": true,
          "is_primary_key": true
        },
        {
          "name": "workstream",
          "field_type": "reference",
          "required": false,
          "description": "the workstream that scopes it; absent outside one (upstream: the workstream directory that holds its state)",
          "is_primary_key": false,
          "references": "workstream",
          "contribution": "MilestoneWorkstream -> workstream"
        }
      ]
    },
    {
      "name": "phase",
      "extension": "@gsd/core",
      "fields": [
        {
          "name": "id",
          "field_type": "string",
          "required": true,
          "is_primary_key": true
        },
        {
          "name": "depends_on",
          "field_type": "reference_list",
          "required": false,
          "description": "Depends on",
          "is_primary_key": false,
          "references": "phase",
          "contribution": "PhaseDependsOn -> phase"
        },
        {
          "name": "goal",
          "field_type": "string",
          "required": true,
          "description": "Goal",
          "is_primary_key": false
        },
        {
          "name": "milestone",
          "field_type": "reference",
          "required": true,
          "description": "the section it sits in",
          "is_primary_key": false,
          "references": "milestone",
          "contribution": "PhaseMilestone -> milestone"
        },
        {
          "name": "requirements",
          "field_type": "reference_list",
          "required": false,
          "description": "Requirements; the requirement reads its phase back as `phase`",
          "is_primary_key": false,
          "references": "requirement",
          "contribution": "PhaseRequirements -> requirement"
        },
        {
          "name": "slug",
          "field_type": "string",
          "required": true,
          "description": "directory NN-slug",
          "is_primary_key": false
        },
        {
          "name": "success_criteria",
          "field_type": "string_list",
          "required": true,
          "description": "Success Criteria (2 to 5, gsd/W103)",
          "is_primary_key": false
        }
      ]
    }
  ],
  "relationships": [
    {
      "name": "PhaseDependsOn",
      "source": "phase",
      "target": "phase",
      "cardinality": "N:M",
      "source_field": "depends_on"
    },
    {
      "name": "PhaseMilestone",
      "source": "phase",
      "target": "milestone",
      "cardinality": "N:1",
      "source_field": "milestone"
    }
  ]
}
```

## DBML

For [dbdiagram.io](https://dbdiagram.io) and the DBML toolchain: a `TableGroup` per extension, a synthetic
`id varchar [pk]` on every table, `[not null]` on required fields, descriptions as notes, and a named `Ref` per
relationship.

```dbml
// Generated by specforge model
// Schema version: 1.0.0

// ── @gsd/core ──

TableGroup "@gsd/core" {
  milestone
  phase
}

Table milestone {
  id varchar [pk]
  workstream varchar [note: 'MilestoneWorkstream -> workstream | the workstream that scopes it; absent outside one (upstream: the workstream directory that holds its state)']
}

Table phase {
  id varchar [pk]
  depends_on text [note: 'PhaseDependsOn -> phase | Depends on']
  goal varchar [not null, note: 'Goal']
  milestone varchar [not null, note: 'PhaseMilestone -> milestone | the section it sits in']
  requirements text [note: 'PhaseRequirements -> requirement | Requirements; the requirement reads its phase back as `phase`']
  slug varchar [not null, note: 'directory NN-slug']
  success_criteria text [not null, note: 'Success Criteria (2 to 5, gsd/W103)']
}

// ── Relationships ──

Ref PhaseDependsOn: phase.depends_on <> phase.id
Ref PhaseMilestone: phase.milestone > milestone.id
```
