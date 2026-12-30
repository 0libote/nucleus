# Uptime notifications and maintenance

Notifications are off by default. Set `NUCLEUS_ALERTS` to the path of a trusted JSON file, set the referenced environment variables through the service manager, and restart Nucleus. Keep only the channels you use. Restart after changing the file or rotating credentials.

```json
[
  {"name":"ops","kind":"webhook","url_env":"OPS_URL","token_env":"OPS_TOKEN"},
  {"name":"phone","kind":"ntfy","url_env":"NTFY_TOPIC_URL","token_env":"NTFY_TOKEN"},
  {"name":"discord","kind":"discord","url_env":"DISCORD_WEBHOOK_URL"},
  {"name":"slack","kind":"slack","url_env":"SLACK_WEBHOOK_URL"},
  {"name":"telegram","kind":"telegram","token_env":"TELEGRAM_BOT_TOKEN","chat_id":"-1001234567890"},
  {"name":"pager","kind":"apprise","url_env":"APPRISE_NOTIFY_URL"}
]
```

Keep the file outside the dashboard and restrict writes to trusted operators. Anyone who can modify it can direct an environment secret to another server. Channel names are visible to monitor users. Use up to 32 unique, nonempty names without surrounding whitespace or control characters. An invalid entry or missing referenced variable fails the entire configuration load.

## Choose channels and maintenance windows

For example, these monitor `options` select two channels and schedule one maintenance window.

```json
{
  "notify": ["ops", "phone"],
  "maintenance": [{"start": 1893456000, "end": 1893459600}]
}
```

Both arrays default to empty. Names match exactly. Duplicate selections deliver once per transition, and removed channels receive nothing. Notifications cover confirmed downtime and recovery. Keep secrets out of monitor names, which appear in alerts.

Maintenance works without notification configuration. Use integer Unix seconds with the start included and the end excluded. The example covers 00:00–01:00 UTC on January 1, 2030. Each end must be later than its start. Overlapping windows keep maintenance active until the last window ends.

## Configure destinations

Each `url_env` variable holds a complete POST URL. Use HTTPS with a trusted certificate. HTTP is accepted only on loopback IPs. Omit URL user information and fragments. Redirects and system proxies are disabled. Webhook, ntfy and Apprise accept an optional `token_env` for a bearer token without the `Bearer ` prefix.

- **Webhook** receives JSON such as `{"id":"abc","name":"Router","status":"down","time":1893459600,"latency":120}`. Recovery uses `"up"`. Time is in Unix seconds and latency in milliseconds.
- **ntfy** receives plain text at the topic URL, for example `https://ntfy.example.org/ops`.
- **Discord** and **Slack** use their incoming webhook URLs.
- **Telegram** uses a bot token and a chat ID supplied as a string. Give the bot permission to post in that chat.
- **Apprise** uses a saved configuration on the Apprise API server. Set the full notification URL, for example `https://apprise.example.org/notify/ops`. Configure downstream providers on that server. Downtime sends type `failure` and recovery sends `success`.

Alerts include up to 400 characters of the monitor name. Targets, options and diagnostic messages are omitted.

## Delivery limits

Each channel processes events in order with up to 64 waiting in memory. A full queue drops the newest event for that channel. Restarting loses queued events. Each attempt has a five-second timeout. Transport failures, HTTP 408, 429 and 5xx get one retry after one second. A retry can duplicate an accepted message if the response was lost. Any 2xx response counts as acceptance. Nucleus logs drops and final failures by channel name.
