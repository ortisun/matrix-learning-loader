# Terminal image for kubernetes-task attempts (ADR 0018): the pinned Alpine
# base of the container profile plus kubectl from the pinned kind node image,
# so the client matches the cluster version and nothing is downloaded.
FROM kindest/node:v1.37.0@sha256:a1ed56cfb0e7b93589bdf97c8cd566405a265939e3620fc4f5de89adff580ae5 AS node

FROM alpine@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf
COPY --from=node /usr/bin/kubectl /usr/local/bin/kubectl
ENV KUBECONFIG=/input/kubeconfig KUBECTL_KUBERC=false HOME=/work
