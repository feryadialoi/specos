# {title}

What this feature is for, in a sentence or two.

<!-- Fill in each part from the requirements and delete the parts that do not fit. Diagrams are
always code blocks as below, never arrows drawn in text. Before handing the spec over, run
`specos lint` and look at every block drawn, in MarkdownOS (mdos) or with codeos preview. -->

## Systems

```mermaid
C4Context
  Person(user, "User", "What they do here")
  System(app, "This service", "What it does")
  System_Ext(other, "Other system", "What it is used for")
  Rel(user, app, "does what", "HTTPS")
  %% IN-001
  Rel(app, other, "asks for what", "HTTPS")
```

## Deployment

```mermaid
C4Deployment
  Deployment_Node(host, "Where it runs", "Kubernetes") {
    Container(api, "This service", "Pod", "What it does")
    ContainerDb(db, "Database", "PostgreSQL", "What it stores")
  }
  Rel(api, db, "reads and writes", "SQL")
```

## Data

```mermaid
erDiagram
  PARENT {
    uuid id PK
    text name "allowed values or length"
  }
  CHILD {
    uuid id PK
    uuid parent_id FK
  }
  PARENT ||--o{ CHILD : has
```

## Flows

```mermaid
sequenceDiagram
  %% FL-001: what this flow does, from the first message to the last
  participant U as User
  participant A as This service
  participant O as Other system
  U->>A: request
  A->>O: what it asks for
  alt it is accepted
    O-->>A: answer
    A-->>U: 201
  else it is refused
    O-->>A: reason
    A-->>U: 422
  end
```

## Decisions

```mermaid
flowchart TD
  start["What comes in"] --> check{"Question?"}
  check -->|yes| one["What happens"]
  check -->|no| two["What happens instead"]
```

## States

```mermaid
stateDiagram-v2
  %% ST-001
  [*] --> First: event
  %% ST-002
  First --> Second: event
  Second --> [*]
```

## API

```openapi
openapi: 3.1.0
info: { title: This service, version: 1.0.0 }
paths:
  /things:
    post:                                                  # API-001
      summary: Create a thing
      requestBody:
        required: true
        content:
          application/json:
            schema: { $ref: '#/components/schemas/NewThing' }
      responses:
        '201':                                             # API-002
          description: Created
          content:
            application/json:
              schema: { $ref: '#/components/schemas/Thing' }
        '400': { description: "Name is empty" }            # API-003
components:
  schemas:
    NewThing:
      type: object
      required: [name]
      properties:
        name: { type: string, maxLength: 40 }
    Thing:
      type: object
      properties:
        id: { type: string, format: uuid }
        name: { type: string }
```

One request and its answer:

```http
POST /things HTTP/1.1
Host: api.example.com
Content-Type: application/json

{"name": "First"}

HTTP/1.1 201 Created
Content-Type: application/json

{"id": "7f9c2ba4-e88f-41d6-9f0a-3f6b1d2c5e10", "name": "First"}
```

## Requirements

- R-001: 
  Why: 
  - AC-001: Given ..., when ..., then ...
- R-002: 

## Success criteria

Measured by a tagged test such as a benchmark; never blocks.

- SC-001: 

## Assumptions

Taken as true; never tested.

- AS-001: 
