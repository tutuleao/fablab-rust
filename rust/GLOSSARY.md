# Glossário

| Termo no app | Significado | Nome em Rust |
|---|---|---|
| aluno / student | conta criada pelo próprio aluno; precisa de aprovação | `role == Student` |
| professor | conta `role: user`; publica direto e tem selo | `role == Teacher` |
| admin | `role: admin`; aprova contas e posts | `role == Admin` |
| status da conta | `pending`, `active`, `rejected` | `AccountStatus` |
| agendamento | reserva de máquina por data/horário | `Booking` |
| máquina | equipamento do Fab Lab | `Machine` |
| visita | uso registrado do espaço por aluno | `StudentVisit` |
| solicitação de visita | pedido enviado pelo ESP32 | `VisitRequest` |
| projeto / post | publicação da aba Projetos | `Post` |
| curtida | like de um usuário em um post | `PostLike` |
| comentário | resposta de um usuário em um post | `PostComment` |
| compartilhamento | registro de link compartilhado (sem repost) | `PostShare` |
| coautor | aluno com autoria compartilhada em um post | `Post.coauthor_id` |
| checklist | itens de segurança conferidos antes do uso | `ChecklistItem` |
| sessão | cookie `fablab_session` assinado | `Session` |
| versão de senha (`pv`) | HMAC do hash atual; invalida sessões antigas | `password_version` |
| dispositivo | ESP32 identificado por `DEVICE_TOKEN` | `DeviceAuth` |
