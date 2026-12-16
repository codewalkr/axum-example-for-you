# ExampleForYou: a web application with Rust and Axum

The example application for the Rust & Axum guide on [codewalker.co.uk](https://codewalker.co.uk/notes/rust/axum/):
a blog with a database, CRUD APIs and web pages, a contact form, user accounts,
administration, payments and monitoring, deployed on OpenShift.

Each chapter of the guide ends with a Git tag of the code at that point:

| Tag | Chapter |
|---|---|
| `ch01-getting-started` | Getting Started |
| `ch02-databases` | Databases |
| `ch03-crud-apis` | CRUD APIs |
| `ch04-web-pages` | Web Pages |
| `ch05-contact-form` | Contact Form |
| `ch06-authentication` | Authentication |
| `ch07-authorisation` | Authorisation |
| `ch08-registration` | User Registration |
| `ch09-site-admin` | Site Admin |
| `ch10-user-profile` | User Profile |
| `ch11-payments` | Payments |
| `ch12-observability` | Observability |
| `ch13-openshift` | OpenShift Deployment |
| `appendix-extras` | CSRF origin check and SEO |

## Running it

You need Rust (see [rustup.rs](https://rustup.rs/)). Then:

```sh
cargo run                 # http://localhost:8000
cargo run --bin seed      # add three sample blog posts
cargo run --bin create_user -- you@example.com Your Name --author --superuser
cargo test
```

Settings come from environment variables, or a `.env` file, all starting `CONF_`:
see `src/config.rs`. Set `CONF_AUTH_SECRET_KEY` (for example from `openssl rand -hex 32`)
so logins survive a restart, and `CONF_ENABLE_APIS=true` for the JSON APIs and Swagger UI at `/docs`.

## Credits

The website theme is [Start Bootstrap's Clean Blog](https://startbootstrap.com/theme/clean-blog)
(MIT licence, see `static/LICENSE-clean-blog`). The CAPTCHA font is Liberation Sans
(SIL Open Font License, see `assets/fonts`).
