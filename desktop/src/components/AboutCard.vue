<script setup lang="ts">
import Icon from './Icon.vue';
</script>

<template>
  <section class="card about" aria-labelledby="about-title">
    <div class="card__head">
      <div>
        <p class="eyebrow eyebrow--muted">О приложении</p>
        <h2 id="about-title" class="card__title">Strandis Desktop 0.1.0</h2>
        <p class="card__sub">Прямой удалённый доступ к рабочему столу в локальной сети.</p>
      </div>
      <span class="badge">LAN-only v1</span>
    </div>

    <ul class="about__list">
      <li>
        <Icon name="network" :size="16" />
        <span>
          <strong>Только локальная сеть.</strong> Соединения устанавливаются напрямую между устройствами — без
          relay-серверов, облака и аккаунтов.
        </span>
      </li>
      <li>
        <Icon name="shield" :size="16" />
        <span>
          <strong>Проверка отпечатка.</strong> Перед вводом пароля приложение показывает код безопасности, который
          нужно сверить с экраном хоста. Несовпадение сохранённого пина блокирует подключение.
        </span>
      </li>
      <li>
        <Icon name="lock" :size="16" />
        <span>
          <strong>Без обхода системной защиты.</strong> Strandis не показывает экран UAC, защищённый рабочий стол и
          экран блокировки Windows — эти области остаются недоступны по соображениям безопасности.
        </span>
      </li>
      <li>
        <Icon name="info" :size="16" />
        <span>
          <strong>Без телеметрии и автоподключения.</strong> Приложение не собирает статистику и не подключается к
          хостам без вашего действия. Хост запускается автоматически при старте Strandis и предназначен для работы в
          локальной сети: подключайтесь с телефона в той же Wi-Fi/LAN и не публикуйте порт в интернет. Strandis можно
          дополнительно добавить в автозапуск Windows.
        </span>
      </li>
    </ul>
  </section>
</template>

<style scoped lang="scss">
.about {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.about .card__head {
  margin-bottom: 0;
}

.about__list {
  display: flex;
  flex-direction: column;
  gap: 10px;
  margin: 0;
  padding: 0;
  list-style: none;
}

.about__list li {
  display: flex;
  align-items: flex-start;
  gap: 9px;
  color: var(--text-muted);
  font-size: 12.5px;
  line-height: 1.5;
}

.about__list :deep(svg) {
  flex: none;
  margin-top: 2px;
  color: var(--accent);
}

.about__list strong {
  color: var(--text-soft);
  font-weight: 650;
}
</style>
