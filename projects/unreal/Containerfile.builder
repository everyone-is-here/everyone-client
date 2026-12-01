ARG BASE_IMAGE=localhost/ue4ss-mod-builder:latest

FROM ${BASE_IMAGE} AS ue4ss

COPY external/RE-UE4SS /opt/RE-UE4SS

RUN find /opt/RE-UE4SS -name .git -prune -exec rm -rf {} + && \
    xwin --accept-license splat --output /opt/xwin

FROM ${BASE_IMAGE}

COPY --from=ue4ss /opt/RE-UE4SS /opt/RE-UE4SS
COPY --from=ue4ss /opt/xwin /opt/xwin

ENV EVERYONE_XWIN_DIR=/opt/xwin
