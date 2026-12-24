# Contract: `workspace.json`

In a folder that the program passes in (004 decides it when there is a program). Replaced atomically, under the
same lock as the AWS files, mode 0600. It holds no secret.

```json
{
  "version": 1,
  "next_id": 4,
  "default_region": "eu-west-1",
  "profiles": ["default", "shop-prod"],
  "integrations": [
    {
      "id": 1,
      "alias": "Example Corp",
      "start_url": "https://example.awsapps.com/start",
      "region": "eu-west-1"
    }
  ],
  "sessions": [
    {
      "id": 2,
      "alias": "Shop Production",
      "kind": {
        "single-sign-on": {
          "integration": 1,
          "account_id": "111122223333",
          "role": "ReadOnlyAccess"
        }
      },
      "profile": "shop-prod",
      "region": "eu-west-1",
      "pinned": false
    }
  ],
  "owned": [
    {
      "file": "/home/me/.aws/credentials",
      "profile": "shop-prod",
      "lines": ["<sha-256, hex>"],
      "added_newline": false,
      "created_file": false
    }
  ]
}
```

| The file is | Then |
|---|---|
| missing | a new workspace with the profile `default` |
| of a higher `version` | an error that says so; the file is not opened for writing, nor are the AWS files |
| not readable or not this form | an error with the line, without its text; the file is left alone |

Until the first release the form may change without a new number. After it, every new field gets one, because an
older app would drop what it does not know.
