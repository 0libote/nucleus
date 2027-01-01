# Authenticated LAN access

Run Nucleus and nginx on the same trusted Linux host. Keep Nucleus on
`127.0.0.1:7576`. Local processes can still read and publish directly. Give
agents only network access through nginx and a separate password. An agent
with shell access to this host can bypass the proxy.

## Set up nginx

1. Reserve a LAN IPv4 address and allow TCP 7575 only from trusted LAN
   clients in your firewall. Keep 7576 closed. Do not publish the backend
   through a container port, another proxy or router forwarding.
2. Install nginx with HTTP SSL, Basic auth and sub_filter support, plus
   `htpasswd` (Debian's `apache2-utils`). Obtain a certificate with the LAN
   IP as an IP subject alternative name from a CA your clients trust.
   Create the directory as in step 3, then install the chain and key as `/etc/nginx/nucleus/fullchain.pem`
   and `/etc/nginx/nucleus/key.pem`. Keep the key root-only.
3. Create credentials. The following assumes the nginx worker group is
   `www-data`. Substitute your worker group if different. Use unique random
   passwords from a password manager. Use `-c` only for the first account
   because it replaces the file.

   ```sh
   sudo install -d -m 0750 -o root -g www-data /etc/nginx/nucleus
   sudo htpasswd -cB /etc/nginx/nucleus/users owner
   sudo htpasswd -B /etc/nginx/nucleus/users agent
   sudo chown root:www-data /etc/nginx/nucleus/users
   sudo chmod 0640 /etc/nginx/nucleus/users
   ```

   The optional `agent` account can GET `/agent.md`, `/example.json`,
   `/board` and `/draft`, and POST `/draft`. It can see private links and
   replace the pending proposal. Only `owner` can open the UI, read
   `/live`, validate or publish. Names and paths are exact. To revoke
   agent access, run `sudo htpasswd -D /etc/nginx/nucleus/users agent`.

4. Copy [nucleus.conf](nucleus.conf) into nginx's `http` context, typically
   `/etc/nginx/conf.d/nucleus.conf`. Replace **every** `192.0.2.10` with
   the reserved address. Dedicate that socket to this server. Start Nucleus
   normally, then run `sudo nginx -t && sudo systemctl reload nginx` on a
   running systemd installation.

Open the exact HTTPS URL, including port 7575. Plain HTTP redirects to HTTPS,
but credentials sent on the first HTTP request would already be exposed.
Never put credentials in links. Configure the agent's HTTP client to use
Basic auth only for this HTTPS origin, then point it at `/agent.md`.
Review the returned link using the owner account.

The proxy rejects foreign Origin headers before stripping Origin and
rewriting Host for Nucleus. Requests without Origin still require login.
The proxy removes Authorization and rewrites loopback links in JavaScript
and plain text, including the draft review URL. Dashboard JSON is unchanged.

The example disables site access and error logs because heartbeat URLs contain secrets. Check any upstream logging separately. For cookie-based access, see the [alternative session proxy](login/README.md).

## Verify

On the host, `ss -lnt 'sport = :7576'` must show only `127.0.0.1:7576`.
From another LAN machine, set the address below and use a trusted CA.
Expect 401, 200, 403 and a failed TCP connection, respectively.

```sh
ip=192.0.2.10
curl -i "https://$ip:7575/board"
curl -i -u owner "https://$ip:7575/board"
curl -i -u owner -H 'Origin: https://other.invalid' "https://$ip:7575/board"
curl --noproxy '*' --connect-timeout 3 "http://$ip:7576/board"
```

Run the integration test from the repository root on an isolated Linux host
with port 7576 free, Python 3, nginx, OpenSSL and `ss` on PATH. Run as an
unprivileged user. It creates temporary credentials, a certificate and a
fresh dashboard, and starts both processes on loopback.

```sh
cargo build --locked
python3 deploy/test.py target/debug/nucleus
```
