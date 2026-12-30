# Security

RustyOffice reads untrusted files, so parser bugs can be security bugs (crashes, hangs, excessive memory use).

Please report vulnerabilities privately through [GitHub security advisories](https://github.com/mixtoko/rustyoffice/security/advisories/new) instead of a public issue. Include the affected version and, if possible, a file that triggers the problem. You should get an answer within a week.

What RustyOffice does with a document from somebody else:

- It never runs macros.
- Opening a document never uses the network or reads other files, except the chapters of a master document (`.odm`), and only from its own folder or those below it. Linked pictures, linked sections, other workbooks and tables of web pages are read only when you ask, after showing where they are.
- Links open only when you click them: `http`, `https` and `mailto` at once, and files after asking. Programs and network paths are never opened.

It goes to the network for nothing else, except for what you ask for or allow: looking for new versions on GitHub, and downloading dictionaries.
