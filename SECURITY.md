# Security Policy

Tachy has no network code. It keeps what you copy in two SQLite files that only
your account can read, and answers on a socket in the folder of the session.

In scope: a copy marked `x-kde-passwordManagerHint` that is read or kept, a
content that reaches a log, a card that another user of the computer can read, a
cleared card that stays in the files, and a copy, a preferences file or a message
on the socket that crashes Tachy, hangs it or makes it write anywhere else.

Known, and not a vulnerability: the files are not encrypted, so a program that
runs under your account can read them, and a password that its program does not
mark is kept like any text.

## Supported versions

There is no release yet: report against the `main` branch. Once releases
exist, only the **latest release** receives security fixes. The fix for a
vulnerability is the next release, not a patch to an older one.

## Reporting a vulnerability

Please report vulnerabilities **privately** via
[GitHub Security Advisories](https://github.com/Project-Colony/Tachy/security/advisories/new)
("Report a vulnerability"). Do not open a public issue for exploitable bugs.

Include the version (`tachy --version`) or the commit, the platform, and the
steps or the file that reproduce it. The report stays private until a fix is
out.
