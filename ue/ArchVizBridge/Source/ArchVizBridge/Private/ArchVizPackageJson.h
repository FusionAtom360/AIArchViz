// SPDX-License-Identifier: MIT
// JSON reading helpers shared by the scene.json parser and the GLB reader.

#pragma once

#include "Dom/JsonObject.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"

namespace ArchViz::PackageJson
{
	using FObjects = TArray<TSharedPtr<FJsonObject>>;

	inline bool Fail(FString& Error, const FString& Why)
	{
		Error = Why;
		return false;
	}

	inline bool ParseObject(const FString& Json, TSharedPtr<FJsonObject>& Out)
	{
		const TSharedRef<TJsonReader<>> Reader = TJsonReaderFactory<>::Create(Json);
		return FJsonSerializer::Deserialize(Reader, Out) && Out.IsValid();
	}

	/** The array `Field` of `Object`, every member an object. */
	inline bool Objects(const FJsonObject& Object, const TCHAR* Field, FObjects& Out)
	{
		const TArray<TSharedPtr<FJsonValue>>* Values = nullptr;
		if (!Object.TryGetArrayField(Field, Values))
		{
			return false;
		}
		for (const TSharedPtr<FJsonValue>& Value : *Values)
		{
			const TSharedPtr<FJsonObject>* Member = nullptr;
			if (!Value->TryGetObject(Member))
			{
				return false;
			}
			Out.Add(*Member);
		}
		return true;
	}

	/** A whole number from 0 up to 2^31 - 1; `Fallback` when absent. */
	inline bool Count(const FJsonObject& Object, const TCHAR* Field, int64& Out, int64 Fallback = -1)
	{
		double Value = static_cast<double>(Fallback);
		if (!Object.TryGetNumberField(Field, Value) && Fallback < 0)
		{
			return false;
		}
		if (!(Value >= 0 && Value <= MAX_int32) || Value != FMath::FloorToDouble(Value))
		{
			return false;
		}
		Out = static_cast<int64>(Value);
		return true;
	}
}
