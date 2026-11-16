use super::{Broker, Business};
use sodashitsu_extension_host::controller::ports::{Features, NoServices, Ports, RunContext};
impl Broker {
    pub(in crate::runtime) fn features(
        &self,
        base: &NoServices,
        context: &RunContext,
    ) -> Business<Features> {
        let mut features = base.features(context)?;
        features.methods.extend(
            [
                "display.set",
                "display.list",
                "display.close",
                "display.features",
            ]
            .into_iter()
            .map(str::to_owned),
        );
        if context
            .allow
            .contains(&sodashitsu_extension_host::registration::Allow::ScriptHtml)
        {
            features.methods.push("display.send".to_owned());
        }
        features.events.extend(
            ["display.action", "display.closed"]
                .into_iter()
                .map(str::to_owned),
        );
        features.display = self.display_features(context)?;
        Ok(features)
    }
}
