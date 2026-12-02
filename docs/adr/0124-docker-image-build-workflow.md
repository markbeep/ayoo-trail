# 0124: Docker image build workflow

Date: 2026-11-19. Migrated from docs/decisions.md (D88).

## Decision

A GitHub Actions workflow (`.github/workflows/docker.yml`) builds the Dockerfile image and pushes it to `ghcr.io/<owner>/<repo>` on pushes to `main` (tags `main`, `latest`, `sha-…`) and on `v*` tags (`1.2.3`, `1.2`); pull requests only build it. linux/amd64 only, with the GitHub Actions layer cache. Uses the built-in `GITHUB_TOKEN` (`packages: write`), no extra secrets.

## Why

Owner asked for a build-and-push action.
