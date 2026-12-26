# Security policy

## Supported versions

Only the [latest release](https://github.com/RubanTome/Prism/releases/latest) gets fixes.

## Report a vulnerability

Please do not describe a vulnerability in a public issue.

Use [**Report a vulnerability**](https://github.com/RubanTome/Prism/security/advisories/new) in the Security tab. If GitHub
does not offer it, open an issue that only asks for a private contact, without any detail.

Say which version you use, what an attacker could do, and how to reproduce it. Prism is maintained by one person in their
free time: expect an answer within days, not hours.

## What matters most

- The installer, the updates and their signature.
- What Prism does with administrator rights, and its use of the PawnIO driver.
- Commands that could damage hardware.
- The connection to Home Assistant and the saved password.

Prism connects to MQTT without TLS. This is known and documented: keep the broker on your home network. Vulnerabilities in
PawnIO itself go to [its authors](https://github.com/namazso/PawnIO).
