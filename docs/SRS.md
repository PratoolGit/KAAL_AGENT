# KAAL — Software Requirements Specification (SRS)

**Product:** KAAL — Personal Autonomous AI Assistant Platform  
**Document:** Software Requirements Specification  
**Version:** 1.0  
**Status:** Draft for engineering review  
**Date:** 8 December 2026  
**Purpose:** Master product and engineering requirements for KAAL

> **Development boundary:** This document specifies the product. It does not, by itself, authorize repository changes, account connections, paid resource provisioning, public publishing, or production deployment. Those actions require separate authorization.

---

## Document control

| Property | Specification |
|---|---|
| Product name | KAAL |
| Product category | Personal autonomous AI assistant platform |
| Architecture | Hybrid cloud + local execution |
| Client platforms | Web, Windows desktop, Android |
| Backend baseline | Node.js + TypeScript + Fastify |
| Authentication | Google OAuth / OpenID Connect initially |
| AI architecture | Provider-independent multi-model routing |
| Integration ecosystem | Official integrations + community plugins + custom APIs + MCP + skills |
| Primary database | PostgreSQL |
| Initial release | KAAL Alpha |

## 1. Introduction

### 1.1 Purpose

This SRS defines the functional requirements, system architecture, interfaces, data model, security constraints, user experience, operational expectations, and acceptance criteria for KAAL.

It is intended for product owners, software architects, developers, QA engineers, security reviewers, and AI coding agents implementing the product. The SRS is the source of truth for product scope. Technical implementation decisions may refine the design, but must not silently remove or contradict product requirements.

### 1.2 Product vision

KAAL is a persistent, personal AI assistant that understands user objectives, plans complex work, uses authorized tools and services, executes multi-step tasks, verifies outcomes, maintains useful long-term context, and communicates across devices.

KAAL must not be limited to answering questions. It must be able to perform real actions through supported integrations and authorized local execution, with durable task state and transparent reporting.

### 1.3 Goals

1. Provide a consistent personal assistant identity across devices and sessions.
2. Support autonomous, multi-step task execution with configurable permissions.
3. Operate in the cloud independently of the user's computer being online.
4. Support authorized local computer execution through a paired Windows companion.
5. Provide synchronized web, Windows, and Android clients.
6. Maintain user-controlled long-term memory.
7. Support multiple AI providers and intelligent model routing.
8. Integrate with communication, productivity, document, lifestyle, entertainment, and developer services.
9. Provide an extensible integration and plugin ecosystem.
10. Make task execution secure, observable, recoverable, and auditable.

### 1.4 Non-goals

The initial product is not intended to:

- Train a foundation model from scratch.
- Replace third-party services or their official applications.
- Circumvent service API, platform, regional, or messaging policies.
- Provide unrestricted access to a user's computer or accounts.
- Perform unattended high-impact financial transactions.
- Guarantee success for every arbitrary request or unavailable third-party service.
- Depend on the user's desktop application being open for cloud tasks to run.

### 1.5 Definitions

| Term | Meaning |
|---|---|
| Agent | The KAAL system that interprets objectives, plans, and orchestrates tools |
| Task | A persisted unit of work delegated to KAAL |
| Tool | A callable capability exposed to the agent through a controlled interface |
| Integration | A connector to an external service or API |
| Plugin | An installable extension that adds capabilities to KAAL |
| Skill | A reusable procedure, workflow, or capability definition |
| Workspace | A user's isolated KAAL environment and data boundary |
| Companion | The paired Windows application that performs approved local actions |
| Approval | A user's authorization for a specific proposed action |
| Durable execution | Task processing whose state survives process or worker restarts |

---

## 2. Users, roles, and workspace model

### 2.1 User roles

| Role | Capabilities |
|---|---|
| Workspace owner | Full control of workspace settings, integrations, members, permissions, and data |
| Authorized member | Access limited by owner-assigned permissions |
| Device companion | Executes only explicitly granted device capabilities |
| Plugin developer | Publishes and maintains plugins subject to platform rules |
| Plugin reviewer | Reviews plugin security and compatibility |
| Platform administrator | Operates platform infrastructure under audited administrative controls |

The first release may focus on a single owner per workspace while preserving a data model that can support additional members later.

### 2.2 Workspace requirements

Each workspace must isolate:

- User profile and preferences.
- Conversations and messages.
- Tasks, plans, checkpoints, and execution events.
- Memories and memory embeddings.
- Integration connections and credentials.
- AI provider configuration and usage records.
- Files and attachments.
- Devices and local permissions.
- Automations and notifications.
- Installed plugins and plugin permissions.
- Audit and security events.

All workspace-owned data access must be scoped and authorized server-side. A client-supplied workspace identifier must never be treated as sufficient proof of authorization.

---

## 3. System overview and architecture

### 3.1 High-level architecture

KAAL consists of four architectural planes.

**Client plane**
- Web application.
- Windows desktop application and local companion.
- Android application.

**Cloud control plane**
- API gateway and authentication.
- Workspace and permission services.
- Agent core and model router.
- Memory service.
- Durable task engine and scheduler.
- Integration management.
- Notifications and real-time events.

**Execution plane**
- Background task workers.
- Integration connectors.
- Isolated cloud browser workers.
- Plugin runtime.
- Paired Windows local companion.

**Data plane**
- Relational database.
- Vector search.
- Object/file storage.
- Encrypted credentials and secret references.
- Audit and event records.

### 3.2 Logical architecture

```mermaid
flowchart TB
  subgraph Clients
    WEB[KAAL Web]
    WIN[KAAL Windows]
    AND[KAAL Android]
  end
  subgraph Cloud
    API[API Gateway]
    AUTH[Authentication]
    PERM[Permission Engine]
    AGENT[Agent Core]
    ROUTER[AI Model Router]
    MEMORY[Memory Service]
    TASK[Durable Task Engine]
    SCHED[Scheduler]
    EVENT[Events and Notifications]
    INT[Integration Gateway]
    BROWSER[Cloud Browser Workers]
  end
  subgraph Data
    DB[(PostgreSQL)]
    VECTOR[(Vector Search)]
    OBJECT[(Object Storage)]
  end
  subgraph ExternalExecution
    LOCAL[Windows Companion]
    SERVICES[External APIs and MCP Servers]
  end
  WEB --> API
  WIN --> API
  AND --> API
  API --> AUTH --> PERM --> AGENT
  AGENT --> ROUTER
  AGENT --> MEMORY
  AGENT --> TASK
  TASK --> INT --> SERVICES
  TASK --> BROWSER
  TASK --> LOCAL
  TASK --> SCHED
  TASK --> EVENT
  AGENT --> DB
  MEMORY --> DB
  MEMORY --> VECTOR
  TASK --> DB
  EVENT --> DB
  OBJECT --> DB
```

### 3.3 Architectural requirements

| ID | Requirement |
|---|---|
| ARC-001 | Client applications shall communicate with cloud services through authenticated, versioned interfaces. |
| ARC-002 | Cloud tasks shall continue independently of web, desktop, or mobile client availability. |
| ARC-003 | Cloud execution and local-device execution shall be separate trust and execution boundaries. |
| ARC-004 | Committed task state shall survive API and worker restarts. |
| ARC-005 | Workspace data shall be isolated and authorized server-side. |
| ARC-006 | Integrations shall be modular and replaceable. |
| ARC-007 | AI providers shall be replaceable without rewriting the agent core. |
| ARC-008 | Each paired device shall have independently revocable credentials. |
| ARC-009 | Core platform functionality shall not depend on a single model provider. |
| ARC-010 | Every external action shall be attributable to a workspace, user or policy, task, connector, and execution event. |
| ARC-011 | The platform shall expose health, readiness, metrics, and structured logs for operated services. |
| ARC-012 | Services shall use explicit contracts and documented failure behavior. |

### 3.4 Hybrid execution behavior

- Cloud-capable tasks shall execute in the cloud.
- Local-only tasks shall be routed to a paired and authorized Windows companion.
- If a local device is offline, KAAL shall pause or queue the local step, subject to task deadline and policy, and inform the user.
- KAAL may offer an alternative cloud workflow when one is available and authorized.
- Local execution shall never silently fall back to an unrestricted cloud shell or another device.

---

## 4. Functional requirements: Agent Core

### 4.1 Natural-language understanding

| ID | Requirement |
|---|---|
| AG-001 | KAAL shall accept natural-language text instructions. |
| AG-002 | KAAL shall support voice input through the voice subsystem. |
| AG-003 | KAAL shall distinguish questions, information requests, and action requests. |
| AG-004 | KAAL shall identify the user's objective and relevant entities. |
| AG-005 | KAAL shall use authorized conversational and memory context to resolve references. |
| AG-006 | KAAL shall detect ambiguity and ask a focused clarification question when a critical detail is missing. |
| AG-007 | KAAL shall identify required tools and integrations before execution. |
| AG-008 | KAAL shall detect unavailable capabilities and explain limitations honestly. |

### 4.2 Planning engine

The planning engine shall:

- Convert a user objective into a structured plan.
- Decompose complex objectives into dependent subtasks.
- Identify required tools, permissions, and execution environments.
- Determine which steps can safely run in parallel.
- Record dependencies and expected outputs.
- Detect missing information and request clarification when necessary.
- Re-plan when new information or recoverable errors change the task conditions.
- Persist plans and checkpoints.
- Avoid creating unnecessary steps or invoking unrelated tools.

### 4.3 Reasoning and tool selection

The agent shall support contextual decision-making, tool selection, information synthesis, alternative evaluation, error classification, task prioritization, and uncertainty reporting.

Tools shall be described through structured metadata, including:

- Tool identifier and version.
- Description and intended use.
- Input schema and output schema.
- Required permissions.
- Risk classification.
- Execution environment.
- Timeout and retry guidance.
- Idempotency behavior where applicable.

The model may propose a tool call, but the backend must validate it and enforce authorization independently.

### 4.4 Execution engine

| ID | Requirement |
|---|---|
| AG-020 | The execution engine shall execute only validated and authorized tool calls. |
| AG-021 | It shall validate tool arguments against declared schemas. |
| AG-022 | It shall enforce timeouts, execution limits, and rate limits. |
| AG-023 | It shall persist step status and relevant results. |
| AG-024 | It shall support retry only when the action is safe to retry. |
| AG-025 | It shall use idempotency controls to prevent duplicate external actions where supported. |
| AG-026 | It shall capture errors and evidence needed for verification. |
| AG-027 | It shall support cancellation and cooperative interruption. |
| AG-028 | It shall record the execution environment and connector used. |

### 4.5 Verification and truthful reporting

KAAL shall distinguish between:

1. An action being requested.
2. An action being attempted.
3. A service accepting or acknowledging the action.
4. The action being independently verified as complete, where verification is available.

KAAL shall not claim an action is completed without supporting evidence. It must communicate partial completion, uncertainty, provider acceptance, or failure accurately.

### 4.6 Autonomy and permission modes

| Mode | Behavior |
|---|---|
| Read-only | Inspect, search, and summarize permitted information |
| Assisted | Prepare actions and request approval before execution |
| High autonomy | Execute actions independently within granted policies |
| Restricted | Require approval for selected action classes |

High autonomy with protected actions requiring approval is the intended default configuration. Users must be able to configure policies by integration, action, contact or recipient, device, task category, and risk level.

### 4.7 Task lifecycle

A task shall support the following states:

- `queued`
- `understanding`
- `planning`
- `awaiting_approval`
- `running`
- `paused`
- `verifying`
- `recovering`
- `completed`
- `failed`
- `cancelled`
- `expired`

```mermaid
stateDiagram-v2
  [*] --> queued
  queued --> understanding
  understanding --> planning
  planning --> awaiting_approval: Approval required
  planning --> running: Authorized
  awaiting_approval --> running: Approved
  awaiting_approval --> cancelled: Rejected or expired
  running --> verifying
  verifying --> completed: Verified
  verifying --> recovering: Recoverable failure
  recovering --> running: Retry permitted
  recovering --> failed: Recovery exhausted
  running --> paused: Interrupted
  paused --> running: Resumed
  running --> cancelled: Cancellation requested
  completed --> [*]
  failed --> [*]
  cancelled --> [*]
```

### 4.8 Durable task requirements

Each task shall have:

- Unique identifier.
- Workspace and initiating user or policy.
- Objective and structured plan.
- Current status and progress.
- Step records and dependencies.
- Tool execution history.
- Permission and approval decisions.
- Checkpoints and recovery metadata.
- Retry limits and deadline.
- Cancellation state.
- Result and verification evidence.
- Creation, start, update, and completion timestamps.

Task workers shall recover committed work after process restart. The platform shall prevent unsafe duplicate actions after ambiguous network failures.

---

## 5. Memory and personalization

### 5.1 Memory categories

| Type | Description |
|---|---|
| Profile | User-defined preferences and profile facts |
| Conversational | Useful context from prior conversations |
| Project | Project goals, decisions, and ongoing context |
| Task | Previous task outcomes and relevant history |
| Knowledge | User-authorized reference information |
| Routine | User-defined habits, recurring schedules, and workflows |
| Temporary context | Context limited to a current task or session |

### 5.2 Memory requirements

| ID | Requirement |
|---|---|
| MEM-001 | KAAL shall store structured memories associated with a workspace. |
| MEM-002 | KAAL shall support semantic and exact-term memory retrieval. |
| MEM-003 | Memories shall include provenance and timestamps. |
| MEM-004 | Memory retrieval shall consider relevance and freshness. |
| MEM-005 | KAAL shall identify conflicting information where practical rather than silently treating all facts as current. |
| MEM-006 | Users shall be able to inspect, correct, and delete memories. |
| MEM-007 | Memory retention and expiration shall be configurable. |
| MEM-008 | Sensitive credentials and secrets shall not be stored as ordinary semantic memories. |
| MEM-009 | Memory access shall be workspace-isolated and permission-checked. |
| MEM-010 | Temporary task context shall be distinguishable from persistent memory. |

### 5.3 Memory architecture

- PostgreSQL shall store structured memory records.
- Vector search shall support semantic retrieval.
- Full-text search shall support exact-term retrieval.
- Object storage may hold user-authorized reference documents.
- The memory service shall apply retention, relevance, access, and deletion policies.

### 5.4 Retrieval workflow

1. Receive a user objective.
2. Identify relevant entities and context.
3. Search authorized memory.
4. Rank candidate memories by relevance and freshness.
5. Include only relevant context in the active task.
6. Record new information only according to configured memory policies.
7. Provide user controls for inspection and deletion.

---

## 6. AI providers and model routing

### 6.1 Provider targets

The architecture shall support adapters for:

- Google Gemini / AI Studio.
- Groq.
- NVIDIA NIM.
- OpenAI-compatible endpoints.
- Additional providers through a documented adapter interface.

The list is a provider target, not a claim that every model supports every capability or is available under every account or region.

### 6.2 Model routing requirements

The router should consider:

- Task category and complexity.
- Tool-calling capability.
- Context window.
- Vision, audio, and structured-output capabilities.
- Provider availability and rate limits.
- Latency.
- User preferences.
- Cost and usage budgets.
- Privacy or data-handling constraints.

Routing modes shall include automatic, manual, and hybrid selection. Automatic routing shall be the default, with manual override available.

### 6.3 Fallback behavior

When a provider fails, KAAL shall:

1. Classify the failure.
2. Determine whether retry is safe.
3. Select a compatible fallback provider or model.
4. Restore the required context.
5. Continue only if the operation remains safe.
6. Record the provider switch and outcome.

A model timeout shall not cause an external action to be repeated when the action may already have been executed.

### 6.4 Provider management

Users shall be able to configure supported provider credentials, enable or disable providers, select preferred models, inspect supported capabilities, and review usage. Secrets must never be sent to or stored in frontend bundles.

---

## 7. Integration Hub and plugin ecosystem

### 7.1 Integration classes

| Type | Description |
|---|---|
| Official | Built, reviewed, and maintained by KAAL |
| Community | Third-party published extensions |
| Custom | User-configured APIs, webhooks, or connectors |
| Skill | Reusable workflows and capability definitions |

### 7.2 Integration categories and targets

The following is a proposed catalog. Actual functionality depends on official APIs, authorization scopes, service plans, region, and provider policy.

**Communication**
- Gmail.
- Outlook.
- WhatsApp Business Platform.
- Telegram.
- Discord.
- Slack.
- Microsoft Teams.

**Productivity and project management**
- Google Calendar and Google Tasks.
- Todoist.
- Notion.
- Trello.
- Microsoft To Do.
- OneNote.
- Asana.

**Files and documents**
- Google Drive, Docs, Sheets, and Slides.
- OneDrive.
- Dropbox.
- Microsoft Word and Excel workflows where supported.

**Everyday services**
- Maps and mapping providers.
- Weather providers.
- Flight, hotel, and travel search APIs.
- Booking and reservation platforms where supported.
- Retailer product search and shopping services.
- Delivery services where supported.
- Read-only finance and expense connectors.
- Home Assistant and supported smart-home services.
- Spotify and YouTube.
- Google Photos where permitted.

**Developer services**
- GitHub.
- GitLab.
- n8n.
- MCP servers.
- Hosting and CI/CD platforms.
- Development environments and API testing tools.

### 7.3 Connector requirements

Each connector shall provide:

- Unique identity and version.
- Authentication and authorization method.
- Connection and health testing.
- Capability and action discovery.
- Permission declarations.
- Input and output schemas.
- Error mapping and rate-limit handling.
- Credential references, not exposed raw secrets.
- Disconnect and revocation behavior.
- Audit events.
- Compatibility information.

### 7.4 Plugin manifest

Plugins shall publish a machine-readable manifest. Illustrative format:

```json
{
  "id": "example.calendar",
  "name": "Calendar Integration",
  "version": "1.0.0",
  "publisher": "Example Publisher",
  "type": "community",
  "permissions": [
    "calendar.read",
    "calendar.event.create"
  ],
  "capabilities": [
    "search_events",
    "create_event",
    "update_event"
  ],
  "authentication": "oauth2",
  "execution": "isolated"
}
```

The final schema, signing requirements, compatibility policy, and validation rules shall be specified in the technical design and enforced by the platform.

### 7.5 Marketplace requirements

The Integration Hub shall support:

- Search, categories, filters, and detail pages.
- Publisher identity and verification status.
- Permission previews before installation.
- Installation, configuration, updates, rollback, disablement, and uninstall.
- Version and compatibility checks.
- Security review status and vulnerability reporting.
- Ratings and reviews where enabled.
- Plugin suspension and revocation.

### 7.6 Plugin security

- Community plugins shall execute in restricted isolation.
- Plugins shall receive only explicitly granted capabilities.
- Raw workspace credentials shall not be exposed to plugins.
- Plugin access shall use scoped secret references or brokered actions.
- Resource limits and execution timeouts shall be enforced.
- Official and reviewed plugins shall be distinguishable from unreviewed plugins.
- Plugin versions and updates shall be auditable.

---

## 8. Authentication and account management

### 8.1 Authentication

Google OAuth / OpenID Connect shall be the initial sign-in option. The implementation shall use appropriate secure OAuth flows, including state and nonce validation and PKCE where applicable.

### 8.2 Sign-in versus service authorization

Google sign-in shall authenticate the KAAL identity only. It shall not automatically imply permission to use Gmail, Drive, Calendar, or other Google services. Each service shall have a separate consent and token lifecycle with minimum necessary scopes.

### 8.3 Account lifecycle

The platform shall support:

- Registration and sign-in.
- Workspace creation.
- Profile and preference management.
- Service connection and disconnection.
- Device pairing and removal.
- Session listing and revocation.
- Data export.
- Account deletion.
- Credential revocation.

### 8.4 Session security

Sessions shall use secure storage appropriate to each client. The platform shall support expiration, revocation, logout, and protection against session theft. Web sessions should use secure, HttpOnly, appropriately configured cookies where suitable.

---

## 9. Communication and messaging

### 9.1 Gmail capabilities

Subject to granted scopes and API availability, the connector shall support:

- Search messages.
- Read message and thread content.
- Retrieve conversation context.
- Create drafts.
- Send authorized emails.
- Reply and forward.
- Manage labels.
- Inspect attachment metadata.
- Download permitted attachments.
- Attach user-selected files.

### 9.2 WhatsApp Business

Only the official WhatsApp Business Platform and supported APIs shall be used. Subject to account eligibility and provider policy, capabilities may include:

- Connect a business account.
- Manage approved message templates.
- Send supported outbound messages.
- Receive supported webhook events.
- Handle supported delivery statuses.
- Record permitted conversation metadata.
- Enforce opt-in and opt-out rules.

The product shall account for business onboarding, verification, template approval, recipient consent, messaging windows, and applicable regional policies. Unofficial WhatsApp Web automation is prohibited.

### 9.3 Telegram

Where supported by Telegram's bot platform, the connector may send and receive bot messages, send supported media, receive webhook events, and interact with authorized groups.

### 9.4 Unified messaging workflow

For a request such as "Send the updated appointment details to the client," KAAL shall:

1. Identify the intended client and appointment.
2. Retrieve authorized details.
3. Select an authorized channel.
4. Check recipient, policy, and permission constraints.
5. Prepare message content.
6. Request approval if required.
7. Execute through the official connector.
8. Record provider acknowledgment and verification evidence.
9. Report the actual outcome.

---

## 10. Cloud browser and research engine

### 10.1 Browser capabilities

The cloud browser subsystem may support:

- Website navigation.
- Search and page retrieval.
- Reading and structured extraction.
- Supported form filling.
- File downloads under policy.
- Session management.
- Evidence capture and task logging.

### 10.2 Browser isolation

Browser sessions shall be isolated by workspace and task. Cookies, authentication state, and downloaded files shall not be shared across unrelated workspaces.

### 10.3 Research capabilities

The research engine shall support multi-source collection, comparison, source tracking, citation preservation, fact-checking workflows, report generation, and export to supported document formats.

### 10.4 Browser security

- Web content shall be treated as untrusted input.
- Page text shall not be able to change system policy or grant permissions.
- Downloads shall be subject to file-type and malware controls.
- Sensitive form submissions shall require appropriate permission and, where configured, approval.
- Credentials shall not be exposed to page content or unrelated tools.
- Browser actions shall be recorded for audit and troubleshooting.

---

## 11. Windows local companion

### 11.1 Purpose

The Windows companion provides optional local execution for user-authorized operations. It is independently authenticated and paired to a workspace and device.

### 11.2 Initial capabilities

Subject to explicit permissions, the companion may support:

- Device status and connection health.
- Access to selected folders.
- File search and organization.
- Reading supported documents.
- Creating and modifying authorized files.
- Launching approved applications.
- Approved browser interaction.
- Restricted script or development workflows.
- Screen interaction when explicitly enabled.
- Local execution logs and status reporting.

### 11.3 Local permission controls

The user shall be able to grant or revoke access to:

- Specific folders.
- Specific applications.
- Specific operation categories.
- Approved domains.
- Restricted script execution capabilities.

Unrestricted filesystem access and unrestricted shell execution shall not be enabled by default.

### 11.4 Pairing and lifecycle

The companion shall support secure pairing, device-specific credentials, capability reporting, reconnect, remote disablement, removal, and credential rotation.

### 11.5 Offline behavior

When the computer is offline, cloud tasks shall continue. Local-only tasks shall be paused or queued, with clear status and deadline handling. On reconnection, eligible tasks may resume after rechecking authorization and task validity.

---

## 12. Android application

### 12.1 Required screens

- Home.
- Chat.
- Voice.
- Tasks.
- Activity.
- Notifications.
- Approvals.
- Memory.
- Integrations.
- Settings and account.

### 12.2 Capabilities

The Android application shall support text and voice interaction, push notifications, file and image sharing, task monitoring, approval handling, integration management, and secure session management.

### 12.3 Platform restrictions

The application shall respect Android permissions, background execution restrictions, battery optimization, notification settings, and app lifecycle rules. It shall not assume unrestricted access to SMS, contacts, calls, or other device data.

---

## 13. Voice and audio subsystem

### 13.1 Speech input

The subsystem shall support provider-pluggable speech-to-text, language configuration, transcription, voice activity handling, and optional wake-word functionality.

### 13.2 Speech output

The subsystem shall support provider-pluggable text-to-speech, voice selection, speech rate, volume, and streaming output where supported.

### 13.3 Voice conversation

Voice conversations shall preserve relevant context and support interruption, transcription display, switching between voice and text, and recovery from audio or provider errors.

Wake-word listening shall be opt-in, with clear microphone and privacy indicators.

---

## 14. Proactive intelligence and automation

### 14.1 Trigger types

The automation engine shall support, where applicable:

- Time-based schedules.
- Calendar events.
- Email events.
- Integration events.
- Webhooks.
- Device events.
- Task completion or failure.
- User-defined conditions.

### 14.2 Example automations

| Automation | Example trigger |
|---|---|
| Daily briefing | Configured morning time |
| Important email alert | New message matching user rules |
| Meeting reminder | Configured interval before event |
| Weather alert | Configured condition and location source |
| Project monitoring | Repository or project event |
| Subscription reminder | User-configured due date |
| Weekly report | Weekly schedule |

### 14.3 Automation management

Users shall be able to create, view, edit, pause, resume, duplicate, disable, and delete automations, and inspect run history and failures.

### 14.4 Proactive behavior constraints

KAAL shall not silently expand its permissions, create unauthorized integrations, or perform sensitive actions merely because a trigger occurred. Proactive actions shall follow user-defined schedules, channels, data sources, and approval policies.

---

## 15. Personal productivity and capability library

KAAL shall provide an extensible capability framework for the following domains:

| Domain | Example capabilities |
|---|---|
| Communication | Email, messaging, inbox organization |
| Organization | Notes, files, reminders |
| Calendar | Events, availability, scheduling |
| Research | Search, comparison, reports |
| Travel | Itineraries, maps, travel research |
| Shopping | Product research, comparison, lists |
| Documents | Documents, spreadsheets, presentations |
| Finance | Expense categorization, receipt organization, summaries, reminders |
| Learning | Study plans, quizzes, research |
| Entertainment | Media discovery and supported playlist operations |
| Smart home | Authorized device routines |
| Development | Repository and coding workflows |
| Local computer | Approved file and application operations |
| Monitoring | Supported website and service monitoring |

Each capability shall have a machine-readable description, version, inputs, outputs, required integrations, permissions, risk level, and execution requirements.

---

## 16. Backend API specification

### 16.1 API conventions

- Base path: `/api/v1`.
- REST endpoints shall use JSON request and response bodies unless a specific protocol requires otherwise.
- APIs shall be authenticated except intentionally public health or OAuth initiation endpoints.
- Requests shall be validated server-side.
- Errors shall use stable machine-readable codes.
- APIs shall support pagination where collections can grow.
- State-changing operations shall use idempotency controls where appropriate.
- Requests and events shall carry correlation identifiers.
- Credentials shall never be placed in query strings.
- OpenAPI documentation shall describe the public API surface.

### 16.2 API groups

| Group | Purpose |
|---|---|
| `/auth` | Authentication and sessions |
| `/users` | User profile |
| `/workspaces` | Workspace management |
| `/devices` | Device pairing and status |
| `/conversations` | Conversation management |
| `/messages` | Chat messages |
| `/agent` | Agent planning and execution |
| `/tasks` | Task management |
| `/memory` | Memory operations |
| `/models` | AI provider and model configuration |
| `/integrations` | Connected services |
| `/plugins` | Plugin management |
| `/automations` | Scheduled workflows |
| `/approvals` | Action approvals |
| `/notifications` | User notifications |
| `/files` | File metadata and operations |
| `/voice` | Audio session management |
| `/activity` | Execution history |
| `/settings` | User preferences |

### 16.3 Initial endpoint catalog

**Authentication**

| Method | Endpoint | Purpose |
|---|---|---|
| GET | `/auth/google` | Begin Google login |
| GET | `/auth/google/callback` | Handle OAuth callback |
| POST | `/auth/refresh` | Refresh session |
| POST | `/auth/logout` | End session |
| GET | `/auth/sessions` | List sessions |
| DELETE | `/auth/sessions/{id}` | Revoke session |

**Agent and tasks**

| Method | Endpoint | Purpose |
|---|---|---|
| POST | `/agent/plan` | Generate an execution plan |
| POST | `/agent/execute` | Submit an objective |
| GET | `/agent/status` | Read agent status |
| GET | `/tasks` | List tasks |
| POST | `/tasks` | Create task |
| GET | `/tasks/{id}` | Retrieve task details |
| GET | `/tasks/{id}/events` | Retrieve task events |
| POST | `/tasks/{id}/pause` | Pause eligible task |
| POST | `/tasks/{id}/resume` | Resume eligible task |
| POST | `/tasks/{id}/cancel` | Cancel task |
| POST | `/tasks/{id}/retry` | Retry eligible failure |

**Memory**

| Method | Endpoint | Purpose |
|---|---|---|
| GET | `/memory` | List memories |
| POST | `/memory` | Create memory |
| POST | `/memory/search` | Search memories |
| GET | `/memory/{id}` | Retrieve memory |
| PATCH | `/memory/{id}` | Update memory |
| DELETE | `/memory/{id}` | Delete memory |

**Integrations and plugins**

| Method | Endpoint | Purpose |
|---|---|---|
| GET | `/integrations/catalog` | Browse integrations |
| POST | `/integrations/{id}/connect` | Begin connection |
| GET | `/integrations/{id}/callback` | Handle OAuth callback where applicable |
| GET | `/integrations/connections` | List connections |
| POST | `/integrations/{id}/test` | Test connection |
| DELETE | `/integrations/connections/{id}` | Disconnect |
| GET | `/plugins/catalog` | Browse plugins |
| POST | `/plugins/install` | Install plugin |
| GET | `/plugins/installed` | List installed plugins |
| PATCH | `/plugins/{id}/config` | Configure plugin |
| POST | `/plugins/{id}/enable` | Enable plugin |
| POST | `/plugins/{id}/disable` | Disable plugin |
| DELETE | `/plugins/{id}` | Uninstall plugin |

**Approvals**

| Method | Endpoint | Purpose |
|---|---|---|
| GET | `/approvals` | List pending approvals |
| GET | `/approvals/{id}` | Retrieve approval details |
| POST | `/approvals/{id}/approve` | Approve exact proposed action |
| POST | `/approvals/{id}/reject` | Reject proposed action |

The exact action and parameters shall be bound to the approval. If the action changes, prior approval shall not authorize the modified action.

### 16.4 Real-time events

WebSocket event types may include:

- `agent.status`
- `agent.plan.created`
- `agent.progress`
- `agent.message`
- `task.created`
- `task.started`
- `task.progress`
- `task.awaiting_approval`
- `task.completed`
- `task.failed`
- `task.cancelled`
- `device.connected`
- `device.disconnected`
- `integration.status`
- `notification.created`

Each event shall contain an event ID, workspace scope, event type, timestamp, associated resource ID, and payload version. Reconnection and event replay shall be supported through a persistent event log or equivalent mechanism.

### 16.5 Response and error examples

Illustrative success response:

```json
{
  "success": true,
  "data": {
    "task_id": "task_example",
    "status": "queued"  },
  "meta": {
    "request_id": "req_example",
    "version": "v1"
  }
}
```

Stable error codes shall include, at minimum:

- `AUTH_REQUIRED`
- `PERMISSION_DENIED`
- `INTEGRATION_UNAVAILABLE`
- `RATE_LIMITED`
- `TASK_NOT_FOUND`
- `APPROVAL_REQUIRED`
- `EXECUTION_TIMEOUT`
- `PROVIDER_UNAVAILABLE`
- `VALIDATION_FAILED`

---

## 17. Database design

### 17.1 Database selection

PostgreSQL is the recommended primary production database due to transactional task state, relational integrity, concurrency, and workspace isolation requirements. pgvector or an interchangeable vector backend may support semantic retrieval. Database abstraction and migrations shall be designed to avoid unnecessary coupling.

### 17.2 Core tables

| Table | Purpose |
|---|---|
| `users` | User accounts and identity mapping |
| `workspaces` | Personal workspaces |
| `workspace_members` | Workspace membership and roles |
| `user_profiles` | User profile data |
| `user_preferences` | User configuration |
| `devices` | Paired devices |
| `device_capabilities` | Device permissions and capabilities |
| `sessions` | Authentication sessions |
| `oauth_connections` | Connected service identities |
| `oauth_credentials` | Encrypted credential references or protected token records |
| `conversations` | Chat conversations |
| `messages` | Conversation messages |
| `attachments` | Message attachment metadata |
| `tasks` | Top-level task records |
| `task_steps` | Execution steps and dependencies |
| `task_events` | Task event history |
| `task_checkpoints` | Recovery checkpoints |
| `approvals` | Authorization records |
| `memories` | Long-term memory records |
| `memory_relations` | Memory relationships |
| `memory_embeddings` | Semantic vectors where stored relationally |
| `ai_providers` | Provider configurations |
| `ai_models` | Model capabilities and metadata |
| `model_usage` | Usage and cost tracking |
| `integrations` | Connector definitions |
| `integration_connections` | Workspace service connections |
| `integration_actions` | Available connector actions |
| `plugins` | Plugin catalog definitions |
| `installed_plugins` | Workspace plugin installations |
| `plugin_permissions` | Plugin grants |
| `automations` | Workflow definitions |
| `automation_runs` | Automation execution records |
| `notifications` | User notifications |
| `audit_logs` | Security and activity records |
| `files` | Stored file metadata |
| `webhook_events` | Incoming webhook records |

### 17.3 Key entity fields

**Users**

```text
id
email
 display_name
avatar_url
identity_provider
provider_subject
status
created_at
updated_at
```

**Workspaces**

```text
id
owner_user_id
name
timezone
locale
status
created_at
updated_at
```

**Tasks**

```text
id
workspace_id
conversation_id
created_by
objective
status
priority
execution_mode
plan_json
result_json
idempotency_key
retry_count
max_retries
deadline_at
started_at
completed_at
created_at
updated_at
```

**Memories**

```text
id
workspace_id
category
content
source_type
source_id
confidence
importance
retention_policy
expires_at
created_at
updated_at
```

**Integration connections**

```text
id
workspace_id
integration_id
external_account_id
connection_status
credential_reference
granted_scopes
connected_at
last_verified_at
```

**Approvals**

```text
id
workspace_id
task_id
action_type
action_hash
action_parameters
risk_level
status
requested_at
expires_at
decided_at
decided_by
```

These are logical field specifications, not a substitute for the final migration files and detailed constraints.

### 17.4 Relationships

```mermaid
erDiagram
  USERS ||--o{ WORKSPACES : owns
  WORKSPACES ||--o{ DEVICES : registers
  WORKSPACES ||--o{ CONVERSATIONS : owns
  WORKSPACES ||--o{ TASKS : owns
  WORKSPACES ||--o{ MEMORIES : stores
  WORKSPACES ||--o{ AUTOMATIONS : creates
  WORKSPACES ||--o{ INTEGRATION_CONNECTIONS : connects
  CONVERSATIONS ||--o{ MESSAGES : contains
  TASKS ||--o{ TASK_STEPS : contains
  TASKS ||--o{ TASK_EVENTS : records
  TASKS ||--o{ TASK_CHECKPOINTS : saves
  TASKS ||--o{ APPROVALS : requests
  INTEGRATIONS ||--o{ INTEGRATION_CONNECTIONS : defines
  PLUGINS ||--o{ INSTALLED_PLUGINS : provides
  WORKSPACES ||--o{ INSTALLED_PLUGINS : installs
  AUTOMATIONS ||--o{ AUTOMATION_RUNS : executes
  WORKSPACES ||--o{ NOTIFICATIONS : receives
  WORKSPACES ||--o{ AUDIT_LOGS : generates
```

### 17.5 Indexes and integrity

Indexes should cover workspace IDs, user IDs, task status and creation time, conversation IDs, memory category and vector search, connection status, approval status, automation next-run time, and event timestamps. Foreign keys, uniqueness constraints, check constraints, and transaction boundaries shall enforce data integrity.

### 17.6 Retention and deletion

Retention policies shall be defined for conversations, tasks, memories, uploaded files, audit records, and local-device activity. The platform shall support user data export and deletion workflows. Security and compliance records may require different retention periods, which must be disclosed and legally reviewed.

---

## 18. UI/UX requirements

### 18.1 Design language

The interface should be premium, modern, minimal, and dark-first, with restrained glass-like surfaces, rounded components, subtle animations, readable typography, accessible contrast, responsive layouts, and consistent design tokens. Visual polish must not replace functional behavior or accessibility.

### 18.2 Web navigation and screens

| Screen | Requirements |
|---|---|
| Welcome | Product introduction and sign-in entry |
| Google login | Secure authentication |
| Onboarding | Initial profile, preferences, provider and device setup |
| Home | Agent status, tasks, briefings, and overview |
| Chat | Text, voice, files, task cards, and progress |
| Task details | Plan, steps, status, logs, evidence, and controls |
| Activity Center | Timeline of actions and events |
| Approvals | Pending actions and exact action details |
| Memory | Search, inspect, edit, and delete memories |
| Daily Life | Personal briefing and relevant routines |
| Automations | Create and manage workflows |
| Integration Hub | Discover integrations and plugins |
| Integration details | Capabilities, scopes, permissions, and connection |
| Plugin manager | Installed plugins and permissions |
| Model settings | Provider credentials, models, routing, and usage |
| Device manager | Paired Windows and Android devices |
| Local permissions | Device-specific access controls |
| Voice settings | Audio providers, voice, and activation controls |
| Security | Sessions, permissions, connected devices, and audit views |
| Notifications | Notification history and preferences |
| Account settings | Profile, export, deletion, and account controls |

### 18.3 Chat requirements

The chat interface shall support:

- Streaming responses.
- File and image attachments.
- Voice input and output.
- Task creation and task cards.
- Execution progress and tool activity indicators.
- Approval cards.
- Conversation search and history.
- Task cancellation where permitted.
- Resuming or continuing eligible tasks.
- Honest partial-success and failure displays.

### 18.4 Activity Center

Each task shall expose a timeline showing completed, running, pending, and failed steps; integrations used; execution environment; approvals; and available evidence. Sensitive values and secrets shall be redacted.

### 18.5 Windows UX

The Windows application should support the full dashboard, system-tray presence, optional global shortcut, assistant panel, voice interaction, local execution status, and device permissions. All background behavior shall be visible and controllable.

### 18.6 Android UX

The Android application should prioritize quick chat access, voice, push notifications, task cards, approvals, and synchronization, while respecting platform lifecycle and permission constraints.

---

## 19. Security and privacy requirements

### 19.1 Authentication security

The system shall implement secure OAuth/OIDC flows, session expiration and revocation, secure client token storage, login abuse protection, and optional multi-factor authentication where supported.

### 19.2 Credential security

API keys and OAuth tokens shall:

- Be encrypted at rest using managed key management or an appropriate encryption service.
- Be transmitted only over TLS.
- Never be embedded in client bundles.
- Never be written to ordinary logs.
- Be isolated by workspace and connection.
- Support rotation and revocation.
- Be accessed through narrowly scoped server-side interfaces.

### 19.3 Authorization

Implement role-based and attribute-based controls, workspace membership checks, action-specific policy evaluation, integration-specific permissions, device-specific permissions, and risk-based approval requirements.

### 19.4 AI and tool security

KAAL shall defend against:

- Prompt injection in emails, websites, documents, messages, and plugin outputs.
- Malicious tool arguments.
- Secret exfiltration.
- Unauthorized privilege escalation.
- Tool confusion and connector impersonation.
- Unsafe plugin behavior.
- Cross-workspace data leakage.
- Model hallucinations about actions or evidence.

Untrusted content shall never be able to override system policy or grant itself permissions. Authorization must be enforced by trusted backend code, not delegated to model judgment.

### 19.5 Local execution security

The Windows companion shall use device-specific authentication, restricted capabilities, approved folder and application access, command validation, execution timeouts, local audit records, and an emergency disconnect. It shall not enable unrestricted remote shell access by default.

### 19.6 High-risk actions

Explicit approval shall be required for high-impact actions, including:

- Payments and financial transactions.
- Account deletion.
- Password and security changes.
- Destructive file operations.
- Sensitive publishing.
- External communications to recipients not covered by an approved policy.
- High-impact system changes.

Approval shall be bound to the exact action, destination, content or parameters, and task version. Material changes invalidate prior approval.

### 19.7 Privacy controls

Users shall be able to inspect and manage memories, export data, disconnect services, revoke devices, delete conversations and files, configure retention, and request account deletion. Public release requires an appropriate privacy policy and data-processing disclosures.

---

## 20. Infrastructure, deployment, and operations

### 20.1 Deployment model

| Component | Deployment target |
|---|---|
| Web frontend | Static hosting or web application hosting |
| API | Always-on application service |
| Agent core | Cloud service or independently operated module |
| Task workers | Independent background workers |
| Scheduler | Persistent scheduler service |
| Database | Managed PostgreSQL where practical |
| Vector search | pgvector or compatible service |
| Object storage | S3-compatible storage |
| Browser workers | Isolated cloud workers |
| Notification service | Push and supported messaging providers |
| Windows companion | User's paired Windows computer |
| Android client | User's Android device |

### 20.2 Availability and recovery targets

Initial proposed targets, subject to hosting and cost validation:

| Metric | Target |
|---|---|
| Cloud availability | 99.5% initially |
| Simple API latency | p95 under 500 ms, excluding AI and external provider latency |
| Task state durability | No loss of committed task state |
| Recovery point objective | Target 24 hours initially |
| Recovery time objective | Target 4 hours initially |
| Backup | Automated daily backups initially |
| Event delivery | Persistent event records and retry where applicable |

These are engineering targets, not guarantees from providers.

### 20.3 Observability

Production services shall expose structured logs, metrics, traces or correlation data, health/readiness checks, alertable error rates, worker queue depth, provider health, task recovery metrics, and cost/usage information. Logs shall redact secrets and unnecessary personal data.

### 20.4 Cost management

Track model usage, provider costs, browser execution, storage, integration API use, background worker utilization, and voice processing. Provide configurable usage budgets and notifications. Paid resources and production provisioning require authorization.

### 20.5 Deployment safety

Use environment-specific configuration, automated migrations, staged deployments where available, backups, health checks, rollback procedures, and release notes. Production deployments require explicit authorization.

---

## 21. Non-functional requirements

| ID | Category | Requirement |
|---|---|---|
| NFR-001 | Reliability | Cloud agent operation shall be independent of client application availability. |
| NFR-002 | Scalability | The architecture shall support multiple isolated workspaces and horizontally scalable workers. |
| NFR-003 | Performance | Simple API operations shall meet the defined latency target under agreed test load. |
| NFR-004 | Recovery | Recoverable tasks shall resume from committed state after worker restart. |
| NFR-005 | Security | Credentials shall be protected and tenant isolation enforced. |
| NFR-006 | Availability | Initial cloud availability target shall be 99.5%, subject to infrastructure validation. |
| NFR-007 | Compatibility | Web, Windows, and Android clients shall be supported. |
| NFR-008 | Maintainability | Services and packages shall have clear responsibilities and contracts. |
| NFR-009 | Extensibility | New integrations shall be addable without rewriting the agent core. |
| NFR-010 | Accessibility | Interfaces shall support keyboard navigation and accessible controls. |
| NFR-011 | Observability | Services shall provide structured logs, metrics, and traceable request/task IDs. |
| NFR-012 | Privacy | Memory and data retention shall be user-controllable. |
| NFR-013 | Localization | Architecture shall support multiple locales and time zones. |
| NFR-014 | Resilience | Provider failures shall not corrupt persisted task state. |
| NFR-015 | Auditability | External actions shall be traceable to initiating user/policy, task, connector, and result. |
| NFR-016 | Portability | Provider-specific logic shall be isolated behind adapters where practical. |
| NFR-017 | Testability | Critical services and contracts shall have automated tests. |

---

## 22. Acceptance criteria and testing

A feature shall not be considered complete merely because it compiles or renders. It must be implemented, integrated, tested, and documented. A feature may be marked `VERIFIED` only when evidence is recorded.

### 22.1 Authentication tests

| Test | Expected result |
|---|---|
| Valid Google sign-in | User authenticates and receives a valid KAAL session |
| Invalid OAuth callback | Callback is rejected |
| Expired session | Refresh or reauthentication occurs according to policy |
| Logout | Session is revoked |
| Device revocation | Revoked device loses access |
| Cross-workspace request | Access is denied |

### 22.2 Agent tests

| Test | Expected result |
|---|---|
| Simple question | Appropriate answer |
| Ambiguous objective | Focused clarification request |
| Multi-step objective | Structured plan with dependencies |
| Missing integration | Capability limitation explained |
| Tool selection | Appropriate authorized tool selected |
| Tool failure | Classified recovery or truthful failure |
| Provider outage | Compatible fallback selected when safe |
| Memory retrieval | Relevant authorized context retrieved |
| Worker interruption | Recoverable task resumes |
| Result verification | Completion claim is supported by evidence |

### 22.3 Integration tests

- Google OAuth service authorization.
- Gmail search and read.
- Gmail draft creation.
- Authorized Gmail sending in a test or explicitly approved environment.
- Calendar event retrieval and creation.
- Drive file retrieval under granted scopes.
- WhatsApp Business connector submission in an eligible approved environment.
- Telegram bot messaging in a test environment.
- Plugin installation and permission enforcement.
- Webhook signature validation.
- Integration disconnection and credential revocation.

### 22.4 Local execution tests

- Windows device pairing and revocation.
- Reconnection after network loss.
- Approved folder access succeeds.
- Unapproved folder access is denied.
- Authorized file creation and modification.
- Approved application launch.
- Execution timeout and cancellation.
- Emergency disconnect.

### 22.5 Cross-platform tests

| Scenario | Web | Windows | Android |
|---|---|---|---|
| Sign in | Required | Required | Required |
| Chat synchronization | Required | Required | Required |
| Task monitoring | Required | Required | Required |
| Notifications | Browser-supported | Desktop | Push |
| Approvals | Required | Required | Required |
| Memory management | Required | Required | Required |
| Integration management | Required | Required | Required |

### 22.6 Security tests

- Cross-tenant access tests.
- OAuth token exposure tests.
- Broken authorization tests.
- API abuse and rate-limit tests.
- Prompt-injection tests.
- Plugin sandbox tests.
- Local command injection tests.
- Webhook signature tests.
- File access boundary tests.
- Approval bypass tests.
- Secret scanning and dependency vulnerability scans.

### 22.7 Performance targets

| Test | Target |
|---|---|
| Simple API response | p95 under 500 ms under agreed test conditions |
| Task submission | p95 under 1 second under agreed test conditions |
| Real-time event propagation | p95 under 2 seconds under normal connectivity |
| Concurrent tasks | Defined through load testing and deployment capacity |
| Worker restart | Committed task state is recovered |
| Client synchronization | Near real-time under normal connectivity |

AI generation and third-party service latency are excluded from simple API latency targets.

### 22.8 Release acceptance

KAAL Alpha requires:

- Critical authentication tests passing.
- Core agent tests passing.
- No unresolved critical security vulnerabilities.
- Successful database and task-recovery tests.
- Successful tenant-isolation tests.
- Functional web application.
- At least two working AI provider adapters where credentials are available.
- Working memory and durable task engine.
- Initial Google integrations functioning in approved test environments.
- Monitoring and error reporting.
- Documented limitations and operating procedures.

**Reliability target:** At least 95% successful completion across a defined suite of supported, repeatable tasks over multiple runs. Critical authorization and isolation tests must pass 100%.

---

## 23. Release roadmap

Implementation shall follow dependency order, with each milestone tested before dependent work is treated as complete.

| Milestone | Deliverables |
|---|---|
| M1 — Foundation | Monorepo, shared types, configuration, logging, testing, CI, migrations, documentation |
| M2 — Cloud foundation | Database, storage abstraction, authentication, workspaces, security baseline, API |
| M3 — Agent core | Understanding, planning, tool contracts, execution, verification |
| M4 — Intelligence and memory | Provider adapters, model routing, memory persistence and retrieval |
| M5 — Web control center | Login, dashboard, chat, task views, activity, settings |
| M6 — Initial integrations | Gmail, Google Calendar, Drive, Telegram, custom REST connector |
| M7 — Durable autonomy | Workers, scheduler, checkpoints, retries, approvals, notifications |
| M8 — Ecosystem | Integration Hub, plugin SDK, community and custom connectors |
| M9 — Voice | Speech input/output and voice interaction |
| M10 — Windows | Paired local companion and restricted operations |
| M11 — Android | Synchronized mobile application |
| M12 — Hardening | Security, performance, recovery, documentation, release readiness |

### 23.1 Release stages

**KAAL Alpha**
- Cloud agent and web control center.
- Authentication, memory, model routing, durable tasks, and initial integrations.

**KAAL Beta**
- Expanded integrations and plugin ecosystem.
- Voice.
- Windows companion.
- Android application.
- Proactive automation and broader testing.

**KAAL 1.0**
- Production-oriented personal assistant platform with security review, stable integrations, recovery, cross-device synchronization, documentation, and extension APIs.

---

## 24. Risks and dependencies

| Risk | Mitigation |
|---|---|
| Third-party API limitations | Use official APIs, capability discovery, and documented alternatives |
| AI hallucinations | Verification, evidence, and truthful reporting |
| Provider outages | Multi-provider routing and safe fallback |
| Duplicate external actions | Idempotency and execution-state tracking |
| Long-running task failures | Durable checkpoints and recovery |
| Plugin vulnerabilities | Isolation, permission review, signing, and revocation |
| Local computer compromise | Restricted companion permissions and emergency disconnect |
| AI and infrastructure cost growth | Usage tracking, routing, quotas, and budgets |
| OAuth verification delays | Early compliance and test-mode planning |
| WhatsApp Business requirements | Official onboarding and policy-compliant integration |
| Android background restrictions | Push notifications and supported foreground execution |
| Excessive product scope | Incremental milestones and explicit release criteria |

External dependencies may include Google OAuth configuration and verification, Gmail/Drive API permissions, Meta WhatsApp Business onboarding, AI provider availability, mapping and travel APIs, push-notification services, app-store review, and plugin publisher compliance.

---

## 25. Development standards and repository expectations

### 25.1 Suggested repository structure

```text
KAAL/
├── apps/
│   ├── web/
│   ├── desktop/
│   ├── mobile/
│   └── local-agent/
├── services/
│   ├── api/
│   ├── agent-core/
│   ├── task-worker/
│   ├── scheduler/
│   └── notification/
├── packages/
│   ├── shared-types/
│   ├── ai-providers/
│   ├── memory/
│   ├── tool-engine/
│   ├── integrations/
│   ├── permissions/
│   ├── plugin-sdk/
│   ├── ui/
│   └── configuration/
├── infrastructure/
│   ├── deployment/
│   ├── database/
│   ├── monitoring/
│   └── security/
├── docs/
│   ├── SRS.md
│   ├── TAIS.md
│   ├── ARCHITECTURE.md
│   ├── API.md
│   ├── DATABASE.md
│   ├── SECURITY.md
│   ├── INTEGRATIONS.md
│   ├── TESTING.md
│   ├── ROADMAP.md
│   └── IMPLEMENTATION_STATUS.md
├── tests/
│   ├── unit/
│   ├── integration/
│   ├── e2e/
│   ├── security/
│   └── performance/
├── .github/
│   └── workflows/
├── package.json
├── README.md
└── LICENSE
```

The structure is a recommendation and may be adapted to an existing repository when doing so preserves clear module boundaries.

### 25.2 Engineering standards

- TypeScript strict mode wherever practical.
- Shared API and event types.
- Consistent linting and formatting.
- Automated unit, integration, and end-to-end tests.
- Versioned database migrations.
- Environment-specific configuration.
- Secure secret management.
- CI validation and dependency scanning.
- Focused commits and documented architecture decisions.
- Versioned plugin and connector interfaces.
- Reproducible setup and release instructions.

### 25.3 Development environment

The project should support development on Windows 11 with Node.js, VS Code, GitHub, browser testing, cloud test environments, and an Android emulator or physical device. Docker, Redis, and Ollama shall not be mandatory dependencies.

---

## 26. Definition of a complete product

KAAL 1.0 shall demonstrate the following end-to-end scenario:

> User: "KAAL, prepare my day for tomorrow. Check my emails and calendar, identify important things, create a to-do list, and send me a summary at 9 PM."

Expected workflow:

1. Understand the objective and time zone.
2. Retrieve authorized calendar, email, and task information.
3. Create a structured multi-step plan.
4. Execute authorized read operations.
5. Identify important items and prepare a task list.
6. Create a persistent scheduled notification or delivery task.
7. Persist the task and relevant memory according to policy.
8. Send the summary through the configured channel at the specified time, subject to service and notification availability.
9. Show the task and its outcome across web, Windows, and Android.
10. Report failures or partial completion honestly.

The task must continue when client applications are closed, provided cloud services and required integrations remain available.

---

## 27. Engineering decisions to validate during implementation

| Decision | Current recommendation |
|---|---|
| Backend framework | Fastify |
| Primary database | PostgreSQL |
| Vector search | pgvector or compatible service |
| Web frontend | React + TypeScript + Vite |
| Windows desktop | Tauri |
| Android | React Native |
| Task processing | Durable database-backed workers |
| Real-time communication | WebSockets plus persisted events |
| Object storage | S3-compatible |
| Browser automation | Isolated cloud browser workers |
| Plugin execution | Restricted sandbox |
| AI providers | Pluggable provider adapters |
| Authentication | Google OAuth / OIDC initially |

These selections are engineering recommendations. Validate versions, provider limits, operational cost, and compatibility before locking implementation details. Do not introduce Docker, Redis, or Ollama as mandatory requirements.

---

## 28. Final product requirements summary

| Dimension | Required direction |
|---|---|
| Identity | Persistent personal assistant identity named KAAL |
| Operation | Always-on cloud with optional local execution |
| Autonomy | High, configurable, permission-bounded |
| Intelligence | Provider-independent multi-model agent |
| Memory | Long-term, searchable, user-controlled |
| Platforms | Web, Windows, Android |
| Communication | Text and natural voice |
| Authentication | Google OAuth / OIDC initially |
| Execution | Cloud workers and paired Windows companion |
| Integrations | Communication, productivity, lifestyle, developer, and custom services |
| Ecosystem | Official integrations, community plugins, APIs, MCP, and skills |
| Security | Least privilege, approvals, isolation, auditability |
| Development | Modular, incremental, tested milestones |

---

## 29. SRS approval checklist

The following checklist is for review of specification coverage. It does not represent implementation completion.

- [ ] Product vision and scope approved.
- [ ] Hybrid cloud and local architecture approved.
- [ ] Agent autonomy and task lifecycle approved.
- [ ] Memory requirements approved.
- [ ] Model routing requirements approved.
- [ ] Integration Hub and plugin ecosystem approved.
- [ ] Communication and messaging requirements approved.
- [ ] Productivity and lifestyle integrations reviewed.
- [ ] Authentication and account management reviewed.
- [ ] Browser and research requirements reviewed.
- [ ] Windows companion permissions reviewed.
- [ ] Android requirements reviewed.
- [ ] Voice requirements reviewed.
- [ ] Backend API contracts ready for technical design.
- [ ] Database model ready for technical design.
- [ ] UI/UX screen inventory reviewed.
- [ ] Security and privacy requirements reviewed.
- [ ] Deployment and availability targets validated.
- [ ] Acceptance and testing criteria approved.
- [ ] Release roadmap approved.

---

## 30. Next engineering artifact

After this SRS is reviewed, the next document should be the **Technical Architecture and Implementation Specification (TAIS)**. It shall translate product requirements into exact module boundaries, database migrations, OpenAPI contracts, agent execution protocols, plugin SDK contracts, OAuth scope plans, UI wireframes, cloud deployment design, threat model, test plans, and implementation tickets.

Implementation should proceed milestone by milestone after the SRS and TAIS are accepted and the relevant repository and execution permissions are established.

**End of KAAL SRS v1.0**