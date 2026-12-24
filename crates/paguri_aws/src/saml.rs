//! What the page of a company sends to AWS after a login, and the keys for it (012).

use std::fmt;
use std::time::SystemTime;

use aws_sdk_sts::error::ProvideErrorMetadata;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use paguri_core::keys::Keys;
use paguri_core::session::{LoginRole, check_provider, check_role};
use secrecy::{ExposeSecret, SecretString};

use crate::{Client, Error, NO_LONGER, Result};

const FIELD: &str = "SAMLResponse";
const ROLES: &str = "https://aws.amazon.com/SAML/Attributes/Role";
/// Every role allows it.
const HOUR: i32 = 3600;
const NOT_A_LOGIN: Error = Error::WrongInput("The page sent something that is not a login for AWS");

/// Valid for a few minutes. Whoever has it is the person, so it is used up by the one call that
/// takes it.
pub struct LoginResponse {
    text: SecretString,
    roles: Option<Vec<LoginRole>>,
}

impl fmt::Debug for LoginResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LoginResponse")
    }
}

impl LoginResponse {
    /// `form` is the body of the request to the SAML address of AWS.
    pub fn from_form(form: &str) -> Result<Self> {
        let mut fields = form_urlencoded::parse(form.as_bytes());
        let (_, text) = fields.find(|(name, _)| name == FIELD).ok_or(NOT_A_LOGIN)?;
        // Some pages break it into lines.
        let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        let text = SecretString::from(text);
        let xml = STANDARD.decode(text.expose_secret());
        let xml = String::from_utf8(xml.map_err(|_| NOT_A_LOGIN)?);
        let xml = SecretString::from(xml.map_err(|_| NOT_A_LOGIN)?);
        let roles = roles(xml.expose_secret())?;
        Ok(Self { text, roles })
    }

    /// None if only AWS can read them.
    pub fn roles(&self) -> Option<&[LoginRole]> {
        self.roles.as_deref()
    }
}

/// AWS checks the signature; here it is only read what to offer.
fn roles(xml: &str) -> Result<Option<Vec<LoginRole>>> {
    // It refuses a DTD, and with it entities.
    let document = roxmltree::Document::parse(xml).map_err(|_| NOT_A_LOGIN)?;
    let named = |name| {
        document
            .descendants()
            .filter(move |n| n.tag_name().name() == name)
    };
    if document.root_element().tag_name().name() != "Response" {
        return Err(NOT_A_LOGIN);
    }
    if named("EncryptedAssertion").next().is_some() {
        return Ok(None);
    }
    let mut roles = Vec::new();
    let attributes = named("Attribute").filter(|a| a.attribute("Name") == Some(ROLES));
    for value in attributes.flat_map(|a| a.children()) {
        if let Some(role) = value.text().and_then(role)
            && !roles.contains(&role)
        {
            roles.push(role);
        }
    }
    Ok(Some(roles))
}

/// Role and provider with a comma between, in either order. The name of a role may have one too.
fn role(value: &str) -> Option<LoginRole> {
    value.match_indices(',').find_map(|(comma, _)| {
        let (one, two) = (value[..comma].trim(), value[comma + 1..].trim());
        let pair = |role: &str, provider: &str| {
            let fits = check_role(role).is_ok() && check_provider(provider).is_ok();
            fits.then(|| LoginRole {
                role_arn: role.into(),
                provider_arn: provider.into(),
            })
        };
        pair(one, two).or_else(|| pair(two, one))
    })
}

impl Client {
    /// Keys of one hour. AWS asks for no others: the login is the proof.
    pub async fn keys_with_saml(&self, role: &LoginRole, response: LoginResponse) -> Result<Keys> {
        let answer = self
            .sts
            .assume_role_with_saml()
            .role_arn(&role.role_arn)
            .principal_arn(&role.provider_arn)
            .saml_assertion(response.text.expose_secret())
            .duration_seconds(HOUR)
            .send()
            .await;
        let answer =
            answer.map_err(
                |error| match error.as_service_error().and_then(|e| e.code()) {
                    Some("IDPRejectedClaim" | "InvalidIdentityToken" | "AccessDenied") => {
                        Error::LoginRefused
                    }
                    Some("ExpiredTokenException" | "ExpiredToken") => Error::LoginTooOld,
                    Some("RegionDisabledException") => Error::RegionOff,
                    _ => error.into(),
                },
            )?;
        let no_keys = || Error::Unexpected("no keys in it".into());
        let keys = answer.credentials().ok_or_else(no_keys)?;
        let ends_at = SystemTime::try_from(*keys.expiration()).map_err(|_| no_keys())?;
        if ends_at <= SystemTime::now() {
            return Err(NO_LONGER);
        }
        Keys::new(
            keys.access_key_id().into(),
            keys.secret_access_key().into(),
            keys.session_token().into(),
            ends_at,
        )
        .map_err(|_| no_keys())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROLE: &str = "arn:aws:iam::111122223333:role/Developer";
    const PROVIDER: &str = "arn:aws:iam::111122223333:saml-provider/Example";

    fn form(xml: &str) -> String {
        let text = STANDARD.encode(xml);
        let mut form = form_urlencoded::Serializer::new(String::new());
        form.append_pair("RelayState", "").append_pair(FIELD, &text);
        form.finish()
    }

    fn response(values: &[&str]) -> Result<LoginResponse> {
        let values = values
            .iter()
            .map(|v| format!("<a:AttributeValue>{v}</a:AttributeValue>"));
        let values: String = values.collect();
        LoginResponse::from_form(&form(&format!(
            r#"<p:Response xmlns:p="urn:p" xmlns:a="urn:a"><a:Assertion><a:Subject>HIDDEN</a:Subject>
            <a:Attribute Name="other"><a:AttributeValue>{ROLE},{PROVIDER}</a:AttributeValue></a:Attribute>
            <a:Attribute Name="{ROLES}">{values}</a:Attribute></a:Assertion></p:Response>"#
        )))
    }

    #[test]
    fn roles_are_read_in_either_order() {
        let role = |role_arn: &str| LoginRole {
            role_arn: role_arn.into(),
            provider_arn: PROVIDER.into(),
        };
        let comma = "arn:aws:iam::111122223333:role/a,b";
        let response = response(&[
            &format!("{ROLE},{PROVIDER}"),
            &format!("\n {PROVIDER} , {ROLE}x "),
            &format!("{comma},{PROVIDER}"),
            &format!("{ROLE},{PROVIDER}"),
            "something",
            "",
        ]);
        let expected = [role(ROLE), role(&format!("{ROLE}x")), role(comma)];
        assert_eq!(response.unwrap().roles().unwrap(), expected);
    }

    #[test]
    fn a_login_may_have_no_role_or_hide_them() {
        assert_eq!(response(&[]).unwrap().roles(), Some(&[][..]));
        let hidden = "<Response><EncryptedAssertion>x</EncryptedAssertion></Response>";
        let hidden = LoginResponse::from_form(&form(hidden)).unwrap();
        assert!(hidden.roles().is_none());
    }

    #[test]
    fn something_else_is_refused_without_its_text() {
        let entity = r#"<!DOCTYPE x [<!ENTITY e "HIDDEN">]><Response>&e;</Response>"#;
        for wrong in [
            String::new(),
            "Other=HIDDEN".into(),
            "SAMLResponse=HIDDEN!".into(),
            form("HIDDEN"),
            form("<HIDDEN/>"),
            form("<Response>HIDDEN"),
            form(entity),
        ] {
            let error = LoginResponse::from_form(&wrong).unwrap_err();
            assert_eq!(error, NOT_A_LOGIN);
            assert!(!format!("{error} {error:?}").contains("HIDDEN"));
        }
        let response = response(&[]).unwrap();
        assert_eq!(format!("{response:?}"), "LoginResponse");
    }
}
