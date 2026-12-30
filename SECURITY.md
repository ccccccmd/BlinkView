# Security · 安全反馈

For a suspected vulnerability in BlinkView or its installer, use **Security → Report a vulnerability** on the repository when private reporting is enabled. If that option is unavailable, ask a maintainer to enable it without posting sensitive details.

发现查看器或安装包的安全问题时，请优先在仓库的 Security 页面通过「Report a vulnerability」私下报告。若入口未启用，可先请维护者开通。请勿公开敏感细节。

Include the version, Windows build, file format, observed behavior and the smallest safe reproduction you can share. Remove personal images, location metadata, account names and filesystem paths. Do not attach private files to public issues.

请提供软件版本、Windows 版本、文件格式、实际表现和可安全分享的最小复现条件。移除个人照片、位置元数据、账户名和本地路径。请勿在公开 Issue 中上传隐私文件。

Fixes target the latest stable release. Use a matching release manifest when checking package integrity. The current binaries do not carry an Authenticode signature.

安全修复面向最新稳定版。核对文件时请使用同一版本的校验清单。当前程序和安装包未使用 Authenticode 签名。
