<script setup lang="ts">
import StatusPill from './StatusPill.vue';
import HostSettingsForm from './HostSettingsForm.vue';
import PasswordSettingsCard from './PasswordSettingsCard.vue';
import SystemIntegrationCard from './SystemIntegrationCard.vue';
import SavedHostsManager from './SavedHostsManager.vue';
import AboutCard from './AboutCard.vue';
import UpdateCard from './UpdateCard.vue';
import HistoryCard from './HistoryCard.vue';
</script>

<template>
  <section class="screen settings">
    <header class="page-head">
      <div class="page-head__title">
        <p class="eyebrow">Настройки</p>
        <h1>Настройки</h1>
        <p>
          Параметры хоста на этом компьютере, постоянный пароль, интеграция с Windows, сохранённые хосты и журнал
          подключений. Все данные хранятся локально.
        </p>
      </div>
      <StatusPill tone="neutral" :dot="false">Локальные данные</StatusPill>
    </header>

    <div class="settings__grid">
      <div class="settings__col stack stack--lg">
        <HostSettingsForm />
        <PasswordSettingsCard />
        <SystemIntegrationCard />
      </div>
      <div class="settings__col stack stack--lg">
        <SavedHostsManager />
        <AboutCard />
      </div>
    </div>

    <UpdateCard />

    <HistoryCard />
  </section>
</template>

<style scoped lang="scss">
.settings__grid {
  display: grid;
  grid-template-columns: minmax(0, 1.05fr) minmax(0, 0.95fr);
  align-items: start;
  gap: 20px;
}

.settings__col {
  min-width: 0;
}

@media (max-width: 1080px) {
  .settings__grid {
    grid-template-columns: 1fr;
  }
}
</style>
