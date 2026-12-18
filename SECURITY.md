# Security

RustyOffice reads untrusted files, so parser bugs can be security bugs (crashes, hangs, excessive memory use).

Please report vulnerabilities privately through [GitHub security advisories](https://github.com/mixtoko/rustyoffice/security/advisories/new) instead of a public issue. Include the affected version and, if possible, a file that triggers the problem. You should get an answer within a week.

RustyOffice never runs macros, never loads external resources from documents and only opens `http`, `https` and `mailto` links when you click them.
