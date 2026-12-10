# R5 · 上游冻结依赖逐项公告

公开OSV快照为2026-12-10本地下载，原始报告在target/r5/npm-miao-reviewed.json与npm-trss-reviewed.json。以下每条均不直接捆绑于管理器PE/ZIP，但作为按需安装的框架依赖有潜在运行路径；逐调用可达性尚未完成，剩余风险开放。不得因不在管理器包内豁免。

风险等级尚未完成项目上下文核定，表中保留官方CVSS向量；无向量时明确待评估，不臆造低风险。修复列是公告候选修复版本，不保证可直接替换冻结依赖。处置均为审查实际调用、兼容升级并重冻锁/原生插件回归，当前未实施，禁止宣称这些条目已修复。

| 框架 | 公告 / 别名 | 组件实际版本 | 公告风险依据 | 候选修复版本 |
| --- | --- | --- | --- | --- |
| Miao | GHSA-3g43-6gmg-66jw CVE-2026-44495 | axios 0.27.2 | CVSS:3.1/AV:N/AC:H/PR:N/UI:N/S:U/C:H/I:L/A:L | 0.31.1 |
| Miao | GHSA-3p68-rc4w-qgx5 CVE-2025-62718 | axios 0.27.2 | CVSS:3.1/AV:N/AC:H/PR:N/UI:N/S:U/C:L/I:L/A:N; CVSS:4.0/AV:N/AC:L/AT:P/PR:N/UI:N/VC:L/VI:L/VA:N/SC:L/SI:L/SA:N | 0.31.0 |
| Miao | GHSA-43fc-jf86-j433 CVE-2026-25639 | axios 0.27.2 | CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:N/A:H | 0.30.3 |
| Miao | GHSA-5c9x-8gcm-mpgx CVE-2026-42034 | axios 0.27.2 | CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:N/A:L | 0.31.1 |
| Miao | GHSA-62hf-57xw-28j9 CVE-2026-42039 | axios 0.27.2 | CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:N/A:H; CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:N/VC:N/VI:N/VA:L/SC:N/SI:N/SA:N | 0.31.1 |
| Miao | GHSA-6chq-wfr3-2hj9 CVE-2026-42035 | axios 0.27.2 | CVSS:3.1/AV:N/AC:H/PR:N/UI:N/S:U/C:H/I:H/A:N | 0.31.1 |
| Miao | GHSA-7q8q-rj6j-mhjq CVE-2026-67319 | axios 0.27.2 | CVSS:4.0/AV:N/AC:H/AT:P/PR:N/UI:N/VC:N/VI:L/VA:N/SC:N/SI:L/SA:N | 0.33.0 |
| Miao | GHSA-898c-q2cr-xwhg CVE-2026-44490 | axios 0.27.2 | CVSS:3.1/AV:N/AC:H/PR:N/UI:N/S:U/C:N/I:L/A:L | 0.32.0 |
| Miao | GHSA-9fr6-4gfg-395g CVE-2026-101902 | axios 0.27.2 | CVSS:4.0/AV:N/AC:L/AT:P/PR:N/UI:N/VC:N/VI:N/VA:N/SC:N/SI:H/SA:N | 0.34.0 |
| Miao | GHSA-fvcv-3m26-pcqx CVE-2026-40175 | axios 0.27.2 | CVSS:3.1/AV:N/AC:H/PR:N/UI:N/S:U/C:L/I:L/A:N | 0.31.0 |
| Miao | GHSA-hfxv-24rg-xrqf CVE-2026-44496 | axios 0.27.2 | CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:N/A:H | 0.32.0 |
| Miao | GHSA-j5f8-grm9-p9fc CVE-2026-44486 | axios 0.27.2 | CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:N/A:N | 0.32.0 |
| Miao | GHSA-jr5f-v2jv-69x6 CVE-2025-27152 | axios 0.27.2 | CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:N/VC:H/VI:N/VA:N/SC:N/SI:N/SA:N/E:P | 0.30.0 |
| Miao | GHSA-m7pr-hjqh-92cm CVE-2026-42038 | axios 0.27.2 | CVSS:3.1/AV:N/AC:H/PR:N/UI:N/S:C/C:H/I:N/A:N | 0.31.1 |
| Miao | GHSA-mmx7-hfxf-jppx CVE-2026-67316 | axios 0.27.2 | CVSS:4.0/AV:N/AC:H/AT:P/PR:N/UI:N/VC:N/VI:L/VA:N/SC:N/SI:N/SA:N | 0.33.0 |
| Miao | GHSA-p92q-9vqr-4j8v CVE-2026-44487 | axios 0.27.2 | CVSS:4.0/AV:N/AC:L/AT:P/PR:N/UI:N/VC:H/VI:N/VA:N/SC:N/SI:N/SA:N | 0.32.0 |
| Miao | GHSA-pf86-5x62-jrwf CVE-2026-42033 | axios 0.27.2 | CVSS:3.1/AV:N/AC:H/PR:N/UI:N/S:U/C:H/I:H/A:N | 0.31.1 |
| Miao | GHSA-pjwm-pj3p-43mv CVE-2026-44492 | axios 0.27.2 | CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:C/C:H/I:N/A:N | 0.32.0 |
| Miao | GHSA-pmwg-cvhr-8vh7 CVE-2026-42043 | axios 0.27.2 | CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:C/C:L/I:L/A:N | 0.31.1 |
| Miao | GHSA-vf2m-468p-8v99 CVE-2026-42036 | axios 0.27.2 | CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:N/A:L | 0.31.1 |
| Miao | GHSA-w9j2-pvgh-6h63 CVE-2026-42041 | axios 0.27.2 | CVSS:3.1/AV:N/AC:H/PR:N/UI:N/S:U/C:L/I:L/A:N | 0.31.1 |
| Miao | GHSA-wf5p-g6vw-rhxx CVE-2023-45857 | axios 0.27.2 | CVSS:3.1/AV:N/AC:L/PR:N/UI:R/S:U/C:H/I:N/A:N | 0.28.0 |
| Miao | GHSA-xhjh-pmcv-23jw CVE-2026-42040 | axios 0.27.2 | CVSS:3.1/AV:N/AC:H/PR:N/UI:N/S:U/C:N/I:L/A:N | 0.31.1 |
| Miao | GHSA-xx6v-rp6x-q39c CVE-2026-42042 | axios 0.27.2 | CVSS:3.1/AV:N/AC:L/PR:N/UI:R/S:U/C:L/I:L/A:N | 0.31.1 |
| Miao | GHSA-fjxv-7rqg-78g4 CVE-2025-7783 | form-data 2.3.3 | CVSS:4.0/AV:N/AC:H/AT:N/PR:N/UI:N/VC:H/VI:H/VA:N/SC:H/SI:H/SA:N | 2.5.4 |
| Miao | GHSA-hmw2-7cc7-3qxx CVE-2026-12143 | form-data 2.3.3 | CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:H/A:N; CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:N/VC:N/VI:H/VA:N/SC:N/SI:N/SA:N | 2.5.6 |
| Miao | GHSA-9wmg-23wv-h297 CVE-2026-140010 | html-minifier 3.5.21 | CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:N/VC:N/VI:N/VA:H/SC:N/SI:N/SA:N | 5.0.1 |
| Miao | GHSA-pfq8-rq6v-vf5m CVE-2022-37620 | html-minifier 3.5.21 | CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:N/A:H; CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:N/VC:N/VI:N/VA:H/SC:N/SI:N/SA:N | 公告无已知修复 |
| Miao | GHSA-4mjr-xmp4-gh2g CVE-2026-82417 | qs 6.5.5 | CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:N/A:L; CVSS:4.0/AV:N/AC:L/AT:P/PR:N/UI:N/VC:N/VI:N/VA:L/SC:N/SI:N/SA:N | 6.16.0 |
| Miao | GHSA-6rw7-vpxm-498p CVE-2025-15284 | qs 6.5.5 | CVSS:3.1/AV:N/AC:H/PR:N/UI:N/S:U/C:N/I:N/A:L; CVSS:4.0/AV:N/AC:L/AT:P/PR:N/UI:N/VC:N/VI:N/VA:L/SC:N/SI:N/SA:L | 6.14.1 |
| Miao | GHSA-p8p7-x288-28g6 CVE-2023-28155 | request 2.88.2 | CVSS:3.1/AV:N/AC:L/PR:N/UI:R/S:C/C:L/I:L/A:N | 公告无已知修复 |
| Miao | GHSA-25mm-r35j-6hgm CVE-2026-140252 | tar 7.5.24 | CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:P/VC:N/VI:N/VA:H/SC:N/SI:N/SA:N | 8.0.0 |
| Miao | GHSA-343g-5v7x-x325 CVE-2026-140118 | tar 7.5.24 | CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:P/VC:N/VI:N/VA:H/SC:N/SI:N/SA:N | 8.0.0 |
| Miao | GHSA-3wwj-8j6r-q339 CVE-2026-140250 | tar 7.5.24 | CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:P/VC:L/VI:H/VA:L/SC:N/SI:N/SA:N | 8.0.0 |
| Miao | GHSA-4pf9-5fpx-xmr6 CVE-2026-140249 | tar 7.5.24 | CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:P/VC:L/VI:H/VA:L/SC:N/SI:N/SA:N | 8.0.0 |
| Miao | GHSA-5qxq-cgm8-6j7r CVE-2026-140119 | tar 7.5.24 | CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:P/VC:N/VI:N/VA:H/SC:N/SI:N/SA:N | 8.0.0 |
| Miao | GHSA-6wwr-g865-f46r CVE-2026-140248 | tar 7.5.24 | CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:P/VC:L/VI:H/VA:L/SC:N/SI:N/SA:N | 8.0.0 |
| Miao | GHSA-72fp-85cc-g945 CVE-2026-140241 | tar 7.5.24 | CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:P/VC:N/VI:N/VA:H/SC:N/SI:N/SA:N | 8.0.0 |
| Miao | GHSA-7c32-79xj-j3jp CVE-2026-140240 | tar 7.5.24 | CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:P/VC:N/VI:N/VA:H/SC:N/SI:N/SA:N | 8.0.2 |
| Miao | GHSA-9239-v992-p74f CVE-2026-140229 | tar 7.5.24 | CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:P/VC:N/VI:N/VA:H/SC:N/SI:N/SA:N | 8.0.0 |
| Miao | GHSA-98v3-7xjr-fg83 CVE-2026-140251 | tar 7.5.24 | CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:P/VC:N/VI:N/VA:H/SC:N/SI:N/SA:N | 8.0.0 |
| Miao | GHSA-9hmx-4f52-v64x CVE-2026-140231 | tar 7.5.24 | CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:P/VC:N/VI:N/VA:H/SC:N/SI:N/SA:N | 8.0.0 |
| Miao | GHSA-ffhw-4r4q-5cwv CVE-2026-140239 | tar 7.5.24 | CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:P/VC:L/VI:H/VA:L/SC:N/SI:N/SA:N | 8.0.0 |
| Miao | GHSA-gvrf-jx37-rjv5 CVE-2026-140247 | tar 7.5.24 | CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:P/VC:L/VI:H/VA:L/SC:N/SI:N/SA:N | 8.0.0 |
| Miao | GHSA-hqgx-p3r3-2cfg CVE-2026-140246 | tar 7.5.24 | CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:P/VC:L/VI:H/VA:L/SC:N/SI:N/SA:N | 8.0.0 |
| Miao | GHSA-jmj2-9c5q-vw73 CVE-2026-140245 | tar 7.5.24 | CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:P/VC:L/VI:H/VA:L/SC:N/SI:N/SA:N | 8.0.0 |
| Miao | GHSA-mhqm-9wj8-w7r4 CVE-2026-140244 | tar 7.5.24 | CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:P/VC:L/VI:H/VA:L/SC:N/SI:N/SA:N | 8.0.0 |
| Miao | GHSA-mpg7-vg3p-wc3m CVE-2026-140238 | tar 7.5.24 | CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:P/VC:L/VI:H/VA:L/SC:N/SI:N/SA:N | 8.0.0 |
| Miao | GHSA-p96f-8xj2-g85p CVE-2026-140237 | tar 7.5.24 | CVSS:4.0/AV:L/AC:L/AT:N/PR:N/UI:N/VC:N/VI:H/VA:N/SC:N/SI:N/SA:N | 8.0.0 |
| Miao | GHSA-qv2w-fc3h-pm27 CVE-2026-140236 | tar 7.5.24 | CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:P/VC:L/VI:H/VA:L/SC:N/SI:N/SA:N | 8.0.0 |
| Miao | GHSA-rgjp-p5j7-w36x CVE-2026-140235 | tar 7.5.24 | CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:P/VC:L/VI:H/VA:L/SC:N/SI:N/SA:N | 8.0.0 |
| Miao | GHSA-wpwg-r92p-fjjh CVE-2026-140234 | tar 7.5.24 | CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:P/VC:N/VI:L/VA:H/SC:N/SI:N/SA:N | 8.0.0 |
| Miao | GHSA-xm6h-2993-3ch9 CVE-2026-140230 | tar 7.5.24 | CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:P/VC:N/VI:N/VA:H/SC:N/SI:N/SA:N | 8.0.0 |
| Miao | GHSA-72xf-g2v4-qvf3 CVE-2023-26136 | tough-cookie 2.5.0 | CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:L/I:L/A:N | 4.1.3 |
| Miao | GHSA-w5hq-g745-h8pq CVE-2026-41907, CVE-2026-41988 | uuid 3.4.0 | CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:H/A:N; CVSS:4.0/AV:N/AC:L/AT:P/PR:N/UI:N/VC:N/VI:L/VA:N/SC:N/SI:N/SA:N | 11.1.1 |
| Miao | GHSA-w5hq-g745-h8pq CVE-2026-41907, CVE-2026-41988 | uuid 8.3.2 | CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:H/A:N; CVSS:4.0/AV:N/AC:L/AT:P/PR:N/UI:N/VC:N/VI:L/VA:N/SC:N/SI:N/SA:N | 11.1.1 |
| TRSS | GHSA-9wmg-23wv-h297 CVE-2026-140010 | html-minifier 3.5.21 | CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:N/VC:N/VI:N/VA:H/SC:N/SI:N/SA:N | 5.0.1 |
| TRSS | GHSA-pfq8-rq6v-vf5m CVE-2022-37620 | html-minifier 3.5.21 | CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:N/A:H; CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:N/VC:N/VI:N/VA:H/SC:N/SI:N/SA:N | 公告无已知修复 |
| TRSS | GHSA-w5hq-g745-h8pq CVE-2026-41907, CVE-2026-41988 | uuid 8.3.2 | CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:H/A:N; CVSS:4.0/AV:N/AC:L/AT:P/PR:N/UI:N/VC:N/VI:L/VA:N/SC:N/SI:N/SA:N | 11.1.1 |
