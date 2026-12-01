ARG PG_BASE=postgres:17.12-trixie@sha256:223efeb196329b55b3b9a13db144956411dbc18e727e59f681c3e0aede6475cf
FROM ${PG_BASE}
RUN --mount=type=bind,source=.,target=/packages \
    cd /packages && sha256sum -c checksums && dpkg -i ./*.deb
COPY init.sql /docker-entrypoint-initdb.d/010-extensions.sql
CMD ["postgres","-c","shared_preload_libraries=pg_cron,pg_stat_statements","-c","cron.database_name=postgres","-c","cron.use_background_workers=on"]
