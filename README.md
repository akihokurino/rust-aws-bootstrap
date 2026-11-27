# Rust App Template For AWS

## Setup

```shell
touch .env .envrc
mise install
mise exec -- lefthook install
```

## Build App

```shell
mise exec -- make build
```

## Run App

```shell
mise exec -- make run-local-db
mise exec -- make run-local-api
```

## API configuration

- Set `CORS_ALLOWED_ORIGINS` to a comma-separated list of trusted browser origins. An empty list disables cross-origin access.
- Use a Cognito ID token from the corresponding user pool for each API. Set `COGNITO_USER_POOL_ID` and `COGNITO_USER_CLIENT_ID` for the user API and `COGNITO_ADMIN_USER_POOL_ID` and `COGNITO_ADMIN_CLIENT_ID` for the admin API. Update the Cognito stack before updating an existing SAM deployment so SAM can import both sets of IDs.
- Users can sign up with email and password, verify their email address, and sign in with SRP. The user API uses the token's `sub` as the application user ID.
- Playground, introspection, and the demo task mutations are available in local debug builds with `IS_LOCAL=true`. The `x-debug-user-id` header also requires a loopback connection and a local host name. An `Authorization` header takes precedence.
- The GraphQL endpoints accept JSON POST requests up to 256 KiB. Outside local development, both schemas cap query depth at 12 and complexity at 200. Local debug builds allow depth 16 and complexity 500 for Playground introspection.

## Deploy App

```shell
mise exec -- make deploy
```

## Create AWS Resources

```shell
1. mise exec -- make ssm-envs
2. mise exec -- aws cloudformation deploy --template-file cfn/network.yaml --stack-name network
3. mise exec -- aws cloudformation deploy --template-file cfn/rds.yaml --stack-name rds
4. mise exec -- aws cloudformation deploy --template-file cfn/bastion.yaml --stack-name bastion
5. mise exec -- aws cloudformation deploy --template-file cfn/s3.yaml --stack-name s3 --parameter-overrides S3BucketNamePrefix=rust-aws-bootstrap
6. mise exec -- aws cloudformation deploy --template-file cfn/sns.yaml --stack-name sns
7. mise exec -- aws cloudformation deploy --template-file cfn/sqs.yaml --stack-name sqs
8. mise exec -- aws cloudformation deploy --template-file cfn/cognito.yaml --stack-name cognito
```

## SeaORM

### Install tools

```shell
mise exec -- sea-orm-cli migrate init
```

## Docker auth

```shell
echo -n "username:personal_access_token" | base64
```

```json
{
  "auths": {
    "https://index.docker.io/v1/": {
      "auth": "<base64-encoded-auth>"
    }
  }
}
```

## Tests

```sh
mise run test
mise run test:integration
```

The first command runs the workspace tests without cloud credentials or Docker. The integration suite starts a disposable PostgreSQL container and applies the workspace migrations, then runs the GraphQL HTTP tests against it. The container is stopped on exit.
