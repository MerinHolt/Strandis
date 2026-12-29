package dev.strandis.controller.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.BasicAlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.strandis.controller.R
import dev.strandis.controller.session.SessionController
import dev.strandis.controller.session.SessionUiState

/**
 * Dark glass dialog that asks the user to compare the host safety code.
 * Mirrors the Settings delete dialog: 80 % translucent glass pane with a shared border and
 * top highlight, so every modal in the app uses the same surface.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun TrustDialog(state: SessionUiState.AwaitingTrust, controller: SessionController) {
    var savePin by remember(state.pin) { mutableStateOf(true) }
    BasicAlertDialog(onDismissRequest = { controller.disconnect() }) {
        Column(
            modifier = Modifier
                .padding(horizontal = 16.dp)
                .widthIn(min = 280.dp, max = 420.dp)
                .fillMaxWidth()
                .glassDialogSurface(ConnectGlass.CardShape)
                .padding(horizontal = 20.dp, vertical = 18.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text(
                text = stringResource(R.string.trust_title),
                color = ConnectGlass.Ink1,
                fontSize = 18.sp,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.semantics { heading() },
            )
            Text(
                text = stringResource(R.string.trust_destination, state.host, state.port),
                color = ConnectGlass.Ink2,
                fontSize = 13.sp,
                lineHeight = 18.sp,
            )
            Text(
                text = stringResource(R.string.trust_hostname, state.hostName),
                color = ConnectGlass.Ink2,
                fontSize = 13.sp,
                lineHeight = 18.sp,
            )
            Text(
                text = stringResource(R.string.trust_code_label),
                color = ConnectGlass.Ink3,
                fontSize = 12.sp,
                fontWeight = FontWeight.Medium,
            )
            ConnectGlassWell(contentPadding = PaddingValues(horizontal = 14.dp, vertical = 14.dp)) {
                Text(
                    text = state.safetyCode,
                    color = ConnectGlass.Ink1,
                    fontFamily = FontFamily.Monospace,
                    fontWeight = FontWeight.Bold,
                    fontSize = 22.sp,
                    letterSpacing = 1.5.sp,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
            Text(
                text = stringResource(R.string.trust_hint),
                color = ConnectGlass.Ink2,
                fontSize = 13.sp,
                lineHeight = 18.sp,
            )
            // Whole row is the checkbox toggle target so TalkBack reads label + state
            // and tapping the text also toggles it.
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(ConnectGlass.WellShape)
                    .toggleable(
                        value = savePin,
                        role = Role.Checkbox,
                        onValueChange = { savePin = it },
                    )
                    .padding(vertical = 2.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Checkbox(
                    checked = savePin,
                    onCheckedChange = null,
                    colors = CheckboxDefaults.colors(
                        checkedColor = ConnectGlass.Ink1,
                        uncheckedColor = ConnectGlass.Ink3,
                        checkmarkColor = ConnectGlass.PrimaryText,
                    ),
                )
                Text(
                    text = stringResource(R.string.trust_save_pin),
                    color = ConnectGlass.Ink1,
                    fontSize = 14.sp,
                )
            }
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 6.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                ConnectGlassPillButton(
                    text = stringResource(R.string.action_cancel),
                    onClick = { controller.disconnect() },
                    kind = ConnectGlassButtonKind.Secondary,
                    minHeight = 48.dp,
                )
                ConnectGlassPillButton(
                    text = stringResource(R.string.trust_confirm),
                    onClick = { controller.confirmTrust(savePin) },
                    kind = ConnectGlassButtonKind.Primary,
                    minHeight = 48.dp,
                )
            }
        }
    }
}
