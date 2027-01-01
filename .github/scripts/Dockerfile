FROM debian:trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates iputils-ping \
    && rm -rf /var/lib/apt/lists/* \
    && install -d -m 0700 -o 10001 -g 10001 /data
COPY nucleus /usr/local/bin/nucleus
COPY LICENSE /usr/share/doc/nucleus/LICENSE
COPY web/art/LICENSE /usr/share/doc/nucleus/Orbit-LICENSE
USER 10001:10001
WORKDIR /data
ENV NUCLEUS_CONTAINER=1
EXPOSE 7576
ENTRYPOINT ["/usr/local/bin/nucleus"]
