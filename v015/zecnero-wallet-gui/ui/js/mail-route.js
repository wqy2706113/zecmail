if (new URLSearchParams(location.search)
        .get('view') !== 'assets') {
        location.replace('mail.html');
    }
