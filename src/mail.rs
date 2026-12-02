use laravel::mail::Mailable;

#[derive(Mailable)]
#[mail(subject = "Confirm your new email address")]
pub struct EmailChangeConfirmation {
    pub url: String,
}

#[derive(Mailable)]
#[mail(subject = "Your email address change was requested")]
pub struct EmailChangeNotice {
    pub name: String,
    pub new_email: String,
}
