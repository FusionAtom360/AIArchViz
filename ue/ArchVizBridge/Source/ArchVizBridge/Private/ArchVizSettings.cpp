// SPDX-License-Identifier: MIT

#include "ArchVizSettings.h"

#include "Misc/ConfigCacheIni.h"

#include <time.h>

namespace
{
	const TCHAR* Section = TEXT("ArchViz");
	const TCHAR* Key = TEXT("MouseSensitivity");
	constexpr float Least = 0.2f;
	constexpr float Most = 5;
}

namespace ArchViz
{
	float Sensitivity()
	{
		float Value = 1;
		GConfig->GetFloat(Section, Key, Value, GGameUserSettingsIni);
		return FMath::Clamp(Value, Least, Most);
	}

	void SetSensitivity(float Value)
	{
		GConfig->SetFloat(Section, Key, FMath::Clamp(Value, Least, Most), GGameUserSettingsIni);
	}

	void SaveSensitivity()
	{
		GConfig->Flush(false, GGameUserSettingsIni);
	}

	float SensitivityAt(float Slider)
	{
		return Least * FMath::Pow(Most / Least, FMath::Clamp(Slider, 0.0f, 1.0f));
	}

	float SliderAt(float Value)
	{
		return FMath::Loge(FMath::Clamp(Value, Least, Most) / Least) / FMath::Loge(Most / Least);
	}

	FString WrittenText(const FDateTime& Utc)
	{
		static const TCHAR* Months[] = { TEXT("Jan"), TEXT("Feb"), TEXT("Mar"), TEXT("Apr"), TEXT("May"), TEXT("Jun"),
			TEXT("Jul"), TEXT("Aug"), TEXT("Sep"), TEXT("Oct"), TEXT("Nov"), TEXT("Dec") };
		// The C library knows the computer's daylight saving rules.
		const __time64_t Seconds = Utc.ToUnixTimestamp();
		tm Local = {};
		if (_localtime64_s(&Local, &Seconds) != 0)
		{
			return FString();
		}
		return FString::Printf(TEXT("%s %d, %d, %d:%02d %s"), Months[Local.tm_mon], Local.tm_mday, Local.tm_year + 1900,
			(Local.tm_hour + 11) % 12 + 1, Local.tm_min, Local.tm_hour < 12 ? TEXT("am") : TEXT("pm"));
	}
}
