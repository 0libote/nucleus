# Public status pages

With native uptime monitoring enabled, set `NUCLEUS_STATUS_PAGES` to the path of a private JSON file and restart Nucleus. Leave it unset or use an empty array to publish nothing. The file is read once at startup. A malformed file fails startup.

Copy monitor IDs from the private `GET /api/uptime` response (`monitors[].monitor.id`). Replace the example IDs and choose public labels. Keep the file outside the web root.

```json
[
  {
    "slug": "services",
    "title": "Service status",
    "groups": [
      {
        "name": "Applications",
        "monitors": [
          {"id": "a1b2c3d4", "label": "Web app"},
          {"id": "cafe1234", "label": "Search"}
        ]
      },
      {
        "name": "Infrastructure",
        "monitors": [{"id": "ff001122", "label": "Network"}]
      }
    ]
  },
  {
    "slug": "search",
    "title": "Search status",
    "groups": [
      {
        "name": "Search",
        "monitors": [{"id": "cafe1234", "label": "Search API"}]
      }
    ]
  }
]
```

Each slug must be unique and contain 1–64 lowercase ASCII letters, digits or hyphens. Supply a nonblank title, at least one named group and at least one labelled monitor per group. Each lowercase hex ID can appear once per page. Group and monitor order follow the file. A deleted or missing monitor appears as unknown.

## What visitors see

Open [the example page](http://127.0.0.1:7576/status/services) locally. It refreshes every minute and uses a same-origin stylesheet with no scripts. Each bar represents one of the last 60 samples, newest on the right. Uptime covers 24 hours and 30 days. A dash means no percentage is available.

| GET path | Response |
| --- | --- |
| `/status/services` | HTML page |
| `/status/services/style.css` | Stylesheet |
| `/status/services/status.json` | Public report |
| `/status/services/badge.svg` | Overall status badge |

The page and badge use the highest priority state present, in descending order of down, unknown, pending, maintenance, paused and up. A page with a single monitor gives a badge for just that service. To link a badge from another site, substitute your public origin in this Markdown.

```md
[![Service status](https://status.example.org/status/services/badge.svg)](https://status.example.org/status/services)
```

The JSON report includes `title`, `status` and ordered `groups`. Each group has a `name` and `monitors`. Each monitor exposes its public `label`, current `status`, last sample `time`, `uptime24` and `uptime30` percentages, `history` as status strings, and `incidents` and `maintenance` as start/end windows. Times are Unix seconds. An open incident has a null end. Missing sample times and percentages are null.

Review all public text and schedules before publishing. Visitors can infer outage patterns and maintenance timing. The report omits internal IDs and names, destinations, tokens, diagnostics and incident messages. Snapshot failures return an empty 503 for HTML, JSON and SVG.

## Optional domain mapping

Nucleus serves every configured page to anyone who can reach its route. A slug provides no access control. Keep the loopback backend and the [authenticated dashboard](deploy/README.md) private.

For a dedicated TLS host such as `status.example.org`, redirect its root to `/status/services`. Allow only GET and HEAD for the four exact paths above. Forward each to the same fixed path on `http://127.0.0.1:7576` with upstream Host `127.0.0.1:7576`. Omit the upstream Origin header for these read-only routes so the backend's loopback origin guard accepts external readers. Preserve the response CSP and no-store headers. Deny all other paths, including the dashboard, push endpoints, private API and other status pages. Apply rate limits at the proxy.

For a second domain, repeat the mapping with its own slug, for example `search.example.org` to `/status/search`. Nucleus selects pages by path. DNS, certificates and access rules belong to the proxy. No domain mapping is installed automatically.
