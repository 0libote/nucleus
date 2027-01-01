# Browser sessions for the LAN site

Use this site **in place of** the Basic-only nginx site. It expects the existing
TLS files, nginx users file, LAN subnet, account names and Nucleus on loopback
port 7576. The example allows only the documentation subnet `192.0.2.0/24`.
Check the owner and agent names in the map and the owner in /verify
against the users file. Requires Python 3, nginx with auth_request, empty_gif,
SSL and sub_filter, and free loopback ports 7578 and 7579. Port 7577 serves a local health probe. Run these commands as root from this directory, setting
`ip` to the server's LAN IPv4 address and `lan` to the trusted IPv4 subnet in CIDR notation first.

The example permits LAN clients to read `/status/homelab` and its status assets
without signing in. Remove that location block if the page should stay private.

```sh
install -d -m 0755 /opt/nucleus-login
install -m 0644 login.py login.html session.js /opt/nucleus-login/
install -m 0644 nucleus-login.service /etc/systemd/system/
systemctl daemon-reload
systemctl enable --now nucleus-login
cp -L /etc/nginx/sites-enabled/nucleus /root/nucleus-before-login.conf
sed -e "s/192[.]0[.]2[.]10/${ip:?set the LAN address}/g" \
    -e "s|192[.]0[.]2[.]0/24|${lan:?set the LAN subnet}|g" site >/etc/nginx/sites-enabled/nucleus
nginx -t && systemctl reload nginx
curl -fsS http://127.0.0.1:7577/healthz -o /dev/null
```

Check / and /uptime in a fresh browser session. Sign out from Dashboard options or the Uptime header. Existing browser-cached Basic credentials take priority until
cleared. Automated clients should send Basic credentials preemptively.
The agent can only read the board, example, instructions and draft, and
submit a draft. Login attempts are limited by client IP. Session cookies are
host-wide, so use a trusted dedicated host. Sessions expire after 12 hours
or when the helper restarts. Restart nucleus-login after password changes or
helper upgrades. The helper reads no credential files. It uses the local nginx
verifier, and only nginx may supply the checked Origin. Keep both loopback
ports private. Serve the matching Nucleus build with the shared theme script.

For rollback restore /root/nucleus-before-login.conf to the nginx site,
test and reload nginx, then disable and stop nucleus-login.

Run `python3 test.py` as an unprivileged user on an isolated Linux host with
nginx and openssl on PATH and ports 7577–7579 free. The test uses an echo
backend, disposable TLS and credentials, and a two-second session lifetime.
