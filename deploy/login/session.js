window.nucleusSignOut = () => {
  const form = document.createElement("form");
  form.method = "post";
  form.action = "/logout";
  document.body.append(form);
  form.submit();
};
const bar = document.querySelector("header > nav");
if (bar) {
  const button = document.createElement("button");
  button.type = "button";
  button.title = "Sign out";
  button.setAttribute("aria-label", "Sign out");
  button.innerHTML = '<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M10 4H4v16h6M10 12h11m-5-5 5 5-5 5"/></svg>';
  button.onclick = window.nucleusSignOut;
  bar.append(button);
}
