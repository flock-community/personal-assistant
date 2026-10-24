# syntax=docker/dockerfile:1

FROM node:22-slim AS client
WORKDIR /client
COPY client/package.json client/package-lock.json ./
RUN npm ci
COPY client/ ./
RUN npm run build

FROM eclipse-temurin:25-jdk AS server
WORKDIR /server
COPY server/ ./
RUN ./gradlew --no-daemon bootJar -x test && cp build/libs/*.jar /app.jar

# The same sqlite-vec release and checksums as the Makefile, for the two architectures Docker runs on.
FROM eclipse-temurin:25-jdk AS vec
ARG TARGETARCH
ARG VEC_VERSION=0.1.9
RUN case "$TARGETARCH" in \
      amd64) arch=x86_64;  sha=b959baa1d8dc88861b1edb337b8587178cdcb12d60b4998f9d10b6a82052d5d7 ;; \
      arm64) arch=aarch64; sha=ea03d39541e478fab5974253c461e1cb5d77742f69e40cf96e3fad5bc309a37c ;; \
      *) echo "no sqlite-vec build for $TARGETARCH" >&2; exit 1 ;; \
    esac \
 && curl -fsSL -o vec.tar.gz "https://github.com/asg017/sqlite-vec/releases/download/v${VEC_VERSION}/sqlite-vec-${VEC_VERSION}-loadable-linux-${arch}.tar.gz" \
 && echo "${sha}  vec.tar.gz" | sha256sum -c - \
 && mkdir /sqlite-vec && tar -xzf vec.tar.gz -C /sqlite-vec

FROM eclipse-temurin:25-jre
RUN useradd --uid 10001 --create-home --shell /usr/sbin/nologin assistant \
 && mkdir /data && chown assistant /data
COPY --from=vec /sqlite-vec/vec0.so /opt/sqlite-vec/vec0.so
COPY --from=server /app.jar /app/app.jar
COPY --from=client /client/dist /app/static
USER assistant
# /data holds the sealed database, the only copy on disk. /run/vault holds the working copy and must be a tmpfs (compose.yaml).
ENV PERSONAL_ASSISTANT_VAULT_FILE=/data/vault.sealed \
    PERSONAL_ASSISTANT_VAULT_WORK_DIR=/run/vault \
    PERSONAL_ASSISTANT_STATIC_DIR=/app/static \
    SPRING_WEB_RESOURCES_STATIC_LOCATIONS=file:/app/static/ \
    SERVER_ADDRESS=0.0.0.0
VOLUME /data
EXPOSE 8080
ENTRYPOINT ["java", "--enable-native-access=ALL-UNNAMED", "-XX:MaxRAMPercentage=50", \
            "-Dpersonal-assistant.sqlite-vec-path=/opt/sqlite-vec/vec0.so", "-jar", "/app/app.jar"]
