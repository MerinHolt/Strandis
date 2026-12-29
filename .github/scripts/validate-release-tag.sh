#!/usr/bin/env bash
# Validate the release tag in GITHUB_REF_NAME as strict vMAJOR.MINOR.PATCH and
# write VERSION and VERSION_CODE to GITHUB_ENV for downstream workflow steps.
set -euo pipefail

tag="${GITHUB_REF_NAME:-}"
if [[ ! "$tag" =~ ^v(0|[1-9][0-9]{0,3})\.(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,2})$ ]]; then
  echo "::error::Release tag '$tag' does not match vMAJOR.MINOR.PATCH (strict semver, no leading zeros, no prerelease or build suffix)." >&2
  exit 1
fi

version="${tag#v}"
IFS='.' read -r major minor patch <<< "$version"
major=$((10#$major))
minor=$((10#$minor))
patch=$((10#$patch))

if (( major > 2000 )); then
  echo "::error::Version '$version' is out of range: major must be <= 2000 for versionCode = major*1000000 + minor*1000 + patch." >&2
  exit 1
fi
if (( major == 0 && minor == 0 && patch == 0 )); then
  echo "::error::Version '0.0.0' is not allowed because Android versionCode must be positive." >&2
  exit 1
fi

version_code=$((major * 1000000 + minor * 1000 + patch))
if [[ -n "${GITHUB_ENV:-}" ]]; then
  {
    echo "VERSION=$version"
    echo "VERSION_CODE=$version_code"
  } >> "$GITHUB_ENV"
fi
echo "Release tag: $tag -> version $version, versionCode $version_code"
