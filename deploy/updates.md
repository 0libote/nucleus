# Updates from Settings

Opening Settings checks GitHub from the server. Main builds track the head of
`main`, Nightly tracks the published nightly release, and Stable tracks the
latest stable release. Nucleus caches a successful check for five minutes and
retries a failed check on the next visit after 30 seconds. Without a host
installer, the Update button shows instructions for your build.

## Enable installation on Linux

Only enable this on a private instance where everyone with write access is
trusted to update and restart the service. Back up your data first. The
button creates an empty file at the absolute path in
`NUCLEUS_UPDATE_REQUEST`. A host service watches that file and installs the
latest build of its configured channel. The request cannot specify commands,
download URLs or a destination. A newer build can land between check and install.

This example assumes a systemd service called `nucleus.service`, a service
account called `nucleus` with write access to `/var/lib/nucleus`, and a
separate installer account called `nucleus-update` that owns
`/opt/nucleus/bin` and its existing Nucleus executable. Keep the installer,
service definitions and source checkout outside the app's writable data.

1. Copy [update.sh](update.sh) to `/usr/local/libexec/nucleus-update` with
   mode 0755. The release installer uses Bash, curl, tar and GNU coreutils.
2. Add `Environment=NUCLEUS_UPDATE_REQUEST=/var/lib/nucleus/update.request`
   under `[Service]` in the Nucleus unit.
3. Save the following as `/etc/systemd/system/nucleus-update.path`.

   ```ini
   [Path]
   PathExists=/var/lib/nucleus/update.request

   [Install]
   WantedBy=multi-user.target
   ```

4. Save this as `/etc/systemd/system/nucleus-update.service`. Match the
   channel to the installed build. For Stable replace `nightly` with `stable`.

   ```ini
   [Service]
   Type=oneshot
   User=nucleus-update
   ExecStart=/usr/local/libexec/nucleus-update nightly /opt/nucleus/bin/nucleus
   ExecStartPost=+/usr/bin/systemctl restart nucleus.service
   ExecStopPost=+/usr/bin/rm -f /var/lib/nucleus/update.request
   ```

   For Main, use these lines in place of ExecStart. Use a clean checkout on
   `main` with the official origin, Git and Cargo available to the installer,
   and the same feature flags as the running build. Omit `--all-features`
   for the default build.

   ```ini
   WorkingDirectory=/opt/nucleus/source
   ExecStart=/usr/local/libexec/nucleus-update main /opt/nucleus/bin/nucleus --all-features
   ```

5. Run `systemctl daemon-reload`, `systemctl enable --now nucleus-update.path`
   and `systemctl restart nucleus.service` as administrator. After updating,
   reload Settings to confirm the installed build. Check
   `journalctl -u nucleus-update.service` for errors.

## Docker Compose

For the published images set `NUCLEUS_UPDATE_REQUEST=/data/update.request`
and watch the corresponding host path in the mounted data directory. Use the
same path for cleanup. Replace the installer service's User, ExecStart and
ExecStartPost lines with the following for a root-managed Compose project in
`/opt/nucleus` with service name `nucleus`. Keep the Compose file and its
environment outside the data directory. Use the `nightly` or `latest` image
tag matching your channel. Pinned tags stay pinned.

```ini
WorkingDirectory=/opt/nucleus
ExecStart=/usr/bin/docker compose up -d --pull always --no-deps nucleus
```

Keep the Docker socket on the host. The container only needs its data volume.
