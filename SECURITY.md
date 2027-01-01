# Security

## Reporting a vulnerability

Use [GitHub private reporting](https://github.com/0libote/nucleus/security/advisories/new) when available. If the form is unavailable, open an issue asking for a private contact channel without disclosing the problem. Keep technical details out of public issues and pull requests.

Include the commit, enabled features, proxy configuration, expected access level and a minimal reproduction using fictional data. Remove credentials, push URLs, cookies, internal addresses and private dashboard exports. Rotate any exposed credentials immediately.

Security fixes target the current main branch. Check the latest code before reporting if you can do so safely.

## Access boundaries

- **Local access.** Any process that can reach the backend can read and change the board. Host and Origin checks do not authenticate users. Keep port 7576 on loopback and use a dedicated account and private state directory.
- **LAN access.** Follow the [nginx guide](deploy/README.md). The agent role can read private links and replace a draft. A process with shell access on the server can bypass those restrictions.
- **Integrations.** Use least-privilege credentials and restrict who can edit [adapter](ADAPTERS.md) and [alert](ALERTS.md) files. They control where the process sends secrets. The live snapshot includes configured links even after removal from the board.
- **Monitoring.** Trusted operators can direct probes to services reachable from the host. Restrict outbound access. Protect monitor files, database backups and push URLs. Suppress sensitive paths in upstream logs.
- **Status pages.** Review [public labels and routes](STATUS.md) before sharing them. The [session proxy](deploy/login/README.md) allows unauthenticated LAN reads of the homelab status page when configured. Keep the monitoring API private.
