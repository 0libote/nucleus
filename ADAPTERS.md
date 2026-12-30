# Read-only integrations

Set `NUCLEUS_INTEGRATIONS` to the path of a JSON file readable by the Nucleus process. Leave it unset to disable integrations. Restart Nucleus after changing the file or rotating credentials.

Keep this file outside the dashboard and restrict writes to trusted operators. Anyone who can edit it can direct a named environment secret to a server they control. Set the named variables through your service manager. Never put credentials in links, exports or this file.

```json
[
  {
    "kind": "proxmox",
    "link": "https://pve.home.arpa:8006",
    "base_url": "https://pve.home.arpa:8006",
    "ca_pem": "/etc/nucleus/pve-root-ca.pem",
    "token_env": "NUCLEUS_PVE_TOKEN"
  },
  {
    "kind": "docker",
    "link": "https://containers.home.arpa",
    "base_url": "http://127.0.0.1:2375",
    "token_env": "NUCLEUS_DOCKER_PROXY_TOKEN"
  },
  {
    "kind": "jellyfin",
    "link": "http://media.home.arpa:8096",
    "base_url": "https://media.home.arpa/jellyfin",
    "token_env": "NUCLEUS_JELLYFIN_KEY"
  },
  {
    "kind": "kuma",
    "link": "https://status.home.arpa/status/home-lab",
    "base_url": "https://status.home.arpa",
    "slug": "home-lab"
  }
]
```

Copy each `link` exactly from the dashboard, including case, path and trailing slash. Each link can appear once. Only `base_url` determines where Nucleus sends requests. Include any reverse proxy path prefix and omit the endpoint, query and fragment. Use HTTPS with a trusted certificate. For a private CA, set the optional `ca_pem` to its PEM certificate file. HTTP is allowed only on a loopback IP such as `127.0.0.1` or `[::1]`.

## Access and counts

- **Proxmox VE** calls `GET /api2/json/cluster/resources`. Set the variable to `user@realm!tokenid=secret` without the `PVEAPIToken=` prefix. Grant audit access only to the intended resources. Counts show online nodes and running QEMU and LXC guests visible to that token, excluding templates.
- **Docker** calls `GET /containers/json?all=true` and counts running containers against all returned containers. Use a read-only proxy that permits only this request. The loopback example assumes such a proxy. Keep the Docker daemon socket private. The optional variable supplies a bearer token for the proxy. Omit `token_env` only when access is already restricted.
- **Jellyfin** calls `GET /Items/Counts` with the API key in `X-Emby-Token` and shows movie and series totals. Use a dedicated key. To limit what a broad key can do, restrict the route and method at a proxy.
- **Uptime Kuma** calls `GET /api/status-page/heartbeat/{slug}` without credentials. Use the slug from a published public status page, such as `home-lab` from `/status/home-lab`. Use only ASCII letters, digits, hyphens and underscores. Omit `token_env`.

Kuma shows one count per monitor using the last heartbeat in each history. For example, `2/4 monitors up · 1 down · 1 pending`. Monitors in maintenance and those with empty histories or unrecognized status codes stay in the total and are listed separately as in maintenance or unknown. If no monitor has a usable heartbeat, the page is unreachable or the response is malformed, the dashboard shows **Data unavailable**.

Each request has a five-second timeout and a 4 MiB response limit. Redirects and system proxies are disabled. Errors omit credentials, destination URLs and response bodies. An unreadable file, duplicate link, invalid entry or missing configured secret fails the entire configuration load.
