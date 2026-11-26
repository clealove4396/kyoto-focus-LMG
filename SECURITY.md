# Security

## Local-first design

The application does not include telemetry, analytics, accounts, or a network
client at runtime. Focus history and settings are stored locally under
`%APPDATA%\TokyoFocusLMG`.

The optional asset-generation scripts in `tools/` contact PixelLab only when a
developer runs them. They read the API key from `.secrets/pixellab_api_key.txt`;
that directory is ignored by Git and is not included in the application or
release archive.

## Reporting

If you find a security issue, please avoid posting a working exploit publicly.
Open a private security advisory on the repository or contact the maintainer
through the repository's configured contact channel.
