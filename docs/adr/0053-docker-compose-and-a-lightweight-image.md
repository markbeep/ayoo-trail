# 0053: Docker compose and a lightweight image

Date: 2026-11-16. Migrated from docs/decisions.md (D17).

## Decision

`docker compose up` runs the full local stack. The server ships as a lightweight image suitable for Kubernetes. Only a Dockerfile and compose file; no k8s manifests or other deployment config.

## Why

Owner.
